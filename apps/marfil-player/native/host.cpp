#include <juce_audio_utils/juce_audio_utils.h>
#include <array>
#include <atomic>
#include <cmath>
#include <future>
#include <deque>
#include <numbers>

#if JUCE_WINDOWS
#include <public.sdk/source/vst/hosting/module.h>
#include <pluginterfaces/vst/ivstaudioprocessor.h>
#include <shlobj.h>
#include <psapi.h>
#elif JUCE_MAC
#include <mach/mach.h>
void setMarfilAuxiliaryApplication();
void setMarfilEditorSpace(void* nativeView, bool fullscreen);
void orderMarfilEditorFront(void* nativeView);
#endif

namespace {
using namespace juce;
var object() { return new DynamicObject; }
void set(var& obj, const Identifier& key, const var& value) { obj.getDynamicObject()->setProperty(key, value); }

int64 privateMemoryBytes() {
   #if JUCE_WINDOWS
    PROCESS_MEMORY_COUNTERS_EX memory{};
    if (GetProcessMemoryInfo(GetCurrentProcess(), reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&memory), sizeof(memory)))
        return int64(memory.PrivateUsage);
   #elif JUCE_MAC
    task_vm_info_data_t memory{};
    auto count = mach_msg_type_number_t(TASK_VM_INFO_COUNT);
    if (task_info(mach_task_self(), TASK_VM_INFO, reinterpret_cast<task_info_t>(&memory), &count) == KERN_SUCCESS)
        return int64(memory.phys_footprint);
   #endif
    return 0;
}

class EditorWindow final : public DocumentWindow {
public:
    explicit EditorWindow(AudioProcessorEditor* editor)
        : DocumentWindow(editor->getAudioProcessor()->getName(), Colours::black, closeButton, false) {
        setUsingNativeTitleBar(true);
        setResizable(editor->isResizable(), false);
        setContentOwned(editor, true);
        centreWithSize(getWidth(), getHeight());
    }
    void attachToDesktop() {
        if (!isOnDesktop()) addToDesktop(getDesktopWindowStyleFlags());
    }
    void closeButtonPressed() override {
        // Keep the native peer attached. Plug-in editors can retain its view across opens.
        setVisible(false);
    }
    bool keyPressed(const KeyPress& key) override {
        if ((key.getKeyCode() == KeyPress::escapeKey && !key.getModifiers().isAnyModifierKeyDown())
            || (key.getKeyCode() == 'W' && key.getModifiers().isCommandDown())) {
            closeButtonPressed();
            return true;
        }
        return DocumentWindow::keyPressed(key);
    }
};

File vstModuleRoot(File module) {
    for (auto parent = module.getParentDirectory(); parent != parent.getParentDirectory(); parent = parent.getParentDirectory())
        if (parent.hasFileExtension("vst3") && parent.isDirectory()) module = parent;
    return module;
}

StringArray vstCategories(const PluginDescription& plugin) {
    StringArray tags;
    tags.addTokens(plugin.category.toLowerCase(), "|", "");
    for (auto& tag : tags) tag = tag.trim();
    return tags;
}

bool requiresInstrumentCheck(const PluginDescription& plugin) {
    if (plugin.pluginFormatName != "VST3") return false;
    const auto tags = vstCategories(plugin);
    const bool instrument = tags.contains("instrument");
    const auto candidate = tags.contains("generator") || tags.contains("synth")
        || tags.contains("sampler") || tags.contains("piano") || tags.contains("drum");
    if (instrument && (candidate || tags.contains("external"))) return false;
    return instrument || candidate || plugin.category.isEmpty() || tags.contains("audio module class");
}

bool isPlayableInstrument(const PluginDescription& plugin) {
    if (!plugin.isInstrument) return false;
    if (plugin.pluginFormatName == "VST3" && !vstCategories(plugin).contains("instrument")) return false;
    // The monitor exposes DAW output routing and declares itself an instrument in its factory.
    if (plugin.name.equalsIgnoreCase("Revoice Pro Monitor")
        && plugin.manufacturerName.containsIgnoreCase("Synchro Arts")) return false;
    return true;
}

void writeScannedClass(XmlElement& result, PluginDescription plugin, AudioPluginFormatManager& formats) {
    if (requiresInstrumentCheck(plugin)) {
        String error;
        auto instance = formats.createPluginInstance(plugin, 48000., 512, error);
        if (instance) {
            const auto* input = instance->getBus(true, 0);
            const auto* output = instance->getBus(false, 0);
            const auto tags = vstCategories(plugin);
            const bool declaredInstrument = tags.contains("instrument") && tags[0] != "fx";
            plugin.isInstrument = instance->acceptsMidi() && output != nullptr
                && output->getDefaultLayout().size() > 0
                && (declaredInstrument || input == nullptr || input->getDefaultLayout().isDisabled());
            if (plugin.isInstrument && !tags.contains("instrument")) plugin.category = "Instrument";
        } else if (!vstCategories(plugin).contains("instrument")) {
            plugin.isInstrument = false;
        }
    } else if (plugin.pluginFormatName == "VST3") {
        plugin.isInstrument = vstCategories(plugin).contains("instrument");
    }
    if (!isPlayableInstrument(plugin)) plugin.isInstrument = false;
    result.addChildElement(plugin.createXml().release());
}

class Host final : public AudioIODeviceCallback, public MidiInputCallback {
public:
    Host() {
        formats.addDefaultFormats();
        auto saved = XmlDocument::parse(settingsFile("audio.xml"));
        error = devices.initialise(0, 2, saved.get(), true);
        devices.addAudioCallback(this);
        devices.addMidiInputDeviceCallback({}, this);
        midiId = settingsFile("midi.txt").loadFileAsString();
        midiChannel = jlimit(0, 16, settingsFile("midi-channel.txt").loadFileAsString().getIntValue());
        if (midiId == "none") midiId.clear();
        else if (midiId.isEmpty()) {
            const auto midi = MidiInput::getAvailableDevices();
            if (!midi.isEmpty()) midiId = midi.getFirst().identifier;
        }
        devices.setMidiInputDeviceEnabled(midiId, midiId.isNotEmpty());
        folders.addLines(settingsFile("folders.txt").loadFileAsString());
        folders.removeEmptyStrings();
        outputLevel = settingsFile("level.txt").existsAsFile() ? settingsFile("level.txt").loadFileAsString().getIntValue() : -12;
        rebuildSessions();
        if (const auto saved = XmlDocument::parse(settingsFile("disabled-instruments.xml"));
            saved && saved->hasTagName("DISABLED")) {
            for (const auto* item : saved->getChildIterator())
                disabled.addIfNotAlreadyThere(item->getStringAttribute("key"));
        }
        if (const auto saved = XmlDocument::parse(settingsFile("plugin-catalog.xml"));
            saved && saved->hasTagName("MARFIL_CATALOG")) {
            for (const auto* entry : saved->getChildIterator()) {
                const auto path = entry->getStringAttribute("path");
                if (!path.isEmpty()) cache.insert_or_assign(path, XmlElement(*entry));
            }
        }
        if (const auto saved = XmlDocument::parse(settingsFile("favorite-instruments.xml"));
            saved && saved->hasTagName("FAVORITES")) {
            for (const auto* item : saved->getChildIterator())
                favorites.addIfNotAlreadyThere(item->getStringAttribute("key"));
        }
        rebuildCatalog();
        idleMemory = privateMemoryBytes();
    }

    ~Host() override {
        alive.reset();
        cancelProbes();
        devices.removeMidiInputDeviceCallback({}, this);
        devices.removeAudioCallback(this);
        editor.reset();
        instrument.reset();
    }

    static File settingsFile(const String& name) {
        const auto override = SystemStats::getEnvironmentVariable("MARFIL_PLAYER_DATA_DIR", {});
        if (File::isAbsolutePath(override)) {
            const File directory(override);
            directory.createDirectory();
            return directory.getChildFile(name);
        }
       #if JUCE_MAC
        auto directory = File::getSpecialLocation(File::userApplicationDataDirectory)
                             .getChildFile("Application Support");
       #else
        auto directory = File::getSpecialLocation(File::userApplicationDataDirectory);
       #endif
        directory = directory.getChildFile("Marfil Player");
        directory.createDirectory();
        return directory.getChildFile(name);
    }

    var request(const var& request) {
        const auto op = request["op"].toString();
        if (op == "status") return status();
        if (op == "refreshSessions") rebuildSessions();
        if (op == "sessionFavorite") return setSessionFavorite(request["file"].toString(), bool(request["favorite"]));
        if (op == "deleteSession") return deleteSession(request["file"].toString());
        if (op == "devices") return deviceList();
        if (op == "scanReport") return scanReport();
        if (op == "instrumentEnabled") return setInstrumentEnabled(request["id"].toString(), bool(request["enabled"]));
        if (op == "instrumentFavorite") return setInstrumentFavorite(request["id"].toString(), bool(request["favorite"]));
        if (op == "cancelScan") {
            if (scanning) {
                cancelProbes();
                pending.clear();
                scanning = false;
                scanCancelled = true;
                saveCache();
            }
            return object();
        }
        if (op == "deviceOutputs") {
            auto response = object();
            Array<var> outputs;
            for (auto* type : devices.getAvailableDeviceTypes())
                if (type->getTypeName() == request["api"].toString()) {
                    type->scanForDevices();
                    for (const auto& name : type->getDeviceNames(false)) outputs.add(name);
                }
            set(response, "outputs", outputs);
            return response;
        }
        if (op == "scan") {
            if (scanning) return failure("A scan is already running.");
            const auto runner = request["runner"].toString();
            if (!File::isAbsolutePath(runner)) return failure("The instrument scanner executable is unavailable.");
            probeRunner = File(runner);
            if (!probeRunner.existsAsFile()) return failure("The instrument scanner executable is unavailable.");
            beginScan(bool(request["retryFailures"]));
        }
        if (op == "folders") {
            StringArray next;
            if (const auto* entries = request["paths"].getArray())
                for (const auto& path : *entries) {
                    const auto text = path.toString();
                    if (!File::isAbsolutePath(text) || !File(text).isDirectory())
                        return failure("Folder is unavailable: " + text);
                    next.addIfNotAlreadyThere(File(text).getFullPathName());
                }
            if (!settingsFile("folders.txt").replaceWithText(next.joinIntoString("\n")))
                return failure("Could not save plugin folders.");
            if (folders != next) {
                if (scanning) {
                    cancelProbes();
                    pending.clear();
                    scanning = false;
                }
                folders = next;
                scanCancelled = false;
                rebuildCatalog();
            }
        }
        if (op == "load") return load(request["id"].toString(), {}, {}, {});
        if (op == "edit") return openEditor(request);
        if (op == "unload") {
            if (loading) return failure("Wait for the current instrument to load.");
            editor.reset();
            const std::scoped_lock lock(audioMutex);
            if (instrument) instrument->releaseResources();
            instrument.reset();
            active = {};
            session.clear();
            activeSessionFile.clear();
        }
        if (op == "note") {
            const auto pitch = jlimit(0, 127, int(request["pitch"]));
            const auto velocity = jlimit(0, 127, int(request["velocity"]));
            enqueue(velocity == 0 ? MidiMessage::noteOff(jmax(1, midiChannel.load()), pitch) :
                                   MidiMessage::noteOn(jmax(1, midiChannel.load()), pitch, uint8(velocity)));
        }
        if (op == "controls") {
            const auto requestedGain = float(request["gain"]);
            gain = std::isfinite(requestedGain) ? jlimit(0.0f, 2.0f, requestedGain) : 1.0f;
            transpose = jlimit(-60, 60, int(request["transpose"]));
            width = jlimit(0.0f, 2.0f, float(request["width"]));
            pan = jlimit(-1.0f, 1.0f, float(request["pan"]));
            if (const auto* cc = request["cc"].getArray(); cc && cc->size() == 3)
                for (int i = 0; i < 3; ++i) ccSource[i] = jlimit(0, 119, int((*cc)[i]));
            if (const auto* map = request["velocityMap"].getArray(); map && map->size() == 128) {
                const std::scoped_lock lock(audioMutex);
                for (int i = 0; i < 128; ++i)
                    velocityMap[size_t(i)] = uint8(jlimit(0, 127, int((*map)[i])));
            }
        }
        if (op == "range") {
            if (request.hasProperty("focused"))
                settingsFile("range.txt").replaceWithText(bool(request["focused"]) ? "1" : "0");
            if (request.hasProperty("statusVisible"))
                settingsFile("status-bar.txt").replaceWithText(bool(request["statusVisible"]) ? "1" : "0");
            if (request.hasProperty("wheelsVisible")
                && !settingsFile("wheels.txt").replaceWithText(bool(request["wheelsVisible"]) ? "1" : "0"))
                return failure("Could not save wheel visibility.");
            auto response = object();
            set(response, "wheelsVisible", settingsFile("wheels.txt").loadFileAsString() != "0");
            set(response, "focused", settingsFile("range.txt").loadFileAsString() == "1");
            set(response, "statusVisible", settingsFile("status-bar.txt").loadFileAsString() != "0");
            return response;
        }
        if (op == "learn") {
            learned = -1;
            learn = jlimit(-1, 2, int(request["index"]));
        }
        if (op == "wheel") {
            auto channel = jmax(1, midiChannel.load());
            if (request["kind"].toString() == "Pitch")
                enqueue(MidiMessage::pitchWheel(channel, jlimit(0, 16383, int(request["value"]) + 8192)));
            else
                enqueue(MidiMessage::controllerEvent(channel, 1, jlimit(0, 127, int(request["value"]))));
        }
        if (op == "click") {
            bpm = jlimit(30, 300, int(request["bpm"]));
            clickGain = jlimit(0.0f, 1.0f, float(request["volume"]));
            click = bool(request["enabled"]);
        }
        if (op == "mute") muted = bool(request["muted"]);
        if (op == "panic") enqueue(MidiMessage::allSoundOff(1));
        if (op == "audio") return configureDevices(request);
        if (op == "save") return saveSession(request["name"].toString(), request["controls"]);
        if (op == "restore") {
            const auto name = request["file"].toString();
            const auto file = sessionFile(name);
            if (file == File{}) return failure("Invalid session filename.");
            auto saved = XmlDocument::parse(file);
            if (!saved || !saved->hasTagName("SESSION")) return failure("Session could not be read.");
            PluginDescription description;
            if (const auto* xml = saved->getChildByName("PLUGIN"); xml && description.loadFromXml(*xml)) {
                MemoryBlock data;
                if (!isPlayableInstrument(description))
                    return failure("This session does not contain a supported instrument.");
                if (!data.fromBase64Encoding(saved->getStringAttribute("state")))
                    return failure("Session contains invalid plugin state.");
                auto id = description.createIdentifierString();
                const auto types = catalog.getTypes();
                const auto exact = std::find_if(types.begin(), types.end(),
                    [&](const auto& plugin) { return plugin.createIdentifierString() == id; });
                if (exact == types.end())
                    for (const auto& plugin : visibleInstruments())
                        if (instrumentKey(plugin) == instrumentKey(description)) {
                            id = plugin.createIdentifierString();
                            break;
                        }
                return load(id, data, saved->getStringAttribute("name"), JSON::parse(saved->getStringAttribute("controls")), name);
            }
            return failure("Session does not identify an instrument.");
        }
        return object();
    }

    void tick() {
        if (!scanning) return;
        const auto now = Time::getMillisecondCounterHiRes();
        for (auto iter = probes.begin(); iter != probes.end();) {
            auto& probe = *iter;
            const bool running = probe.process->isRunning();
            if (running && now < probe.deadline) {
                ++iter;
                continue;
            }
            const auto result = XmlDocument::parse(probe.result);
            if (result && result->hasTagName("PLUGINS") && result->getFirstChildElement() != nullptr) {
                XmlElement entry("MODULE");
                entry.setAttribute("path", probe.path);
                entry.setAttribute("stamp", probe.stamp);
                entry.setAttribute("format", probe.format);
                entry.setAttribute("classifier", 2);
                for (const auto* child : result->getChildIterator())
                    entry.addChildElement(new XmlElement(*child));
                catalogEntry(entry);
                cache.insert_or_assign(probe.path, std::move(entry));
                saveCache();
            } else {
                const auto code = running ? 0u : probe.process->getExitCode();
                const String reason = running
                    ? (probe.factoryOnly ? "Factory probe timed out" : "Scanner timed out after 45 seconds")
                    : code != 0 ? "Scanner exited with code 0x" + String::toHexString(int(code))
                    : "The module reported no compatible audio plug-in classes";
               #if JUCE_WINDOWS
                if (probe.factoryOnly) {
                    if (running) probe.process->kill();
                    probe.result.deleteFile();
                    Probe retry{probe.path, probe.format, probe.stamp};
                    pending.push_back(std::move(retry));
                    iter = probes.erase(iter);
                    continue;
                }
               #endif
                recordFailure(probe.path, reason);
                XmlElement entry("MODULE");
                entry.setAttribute("path", probe.path);
                entry.setAttribute("stamp", probe.stamp);
                entry.setAttribute("format", probe.format);
                entry.setAttribute("classifier", 2);
                entry.setAttribute("error", reason);
                cache.insert_or_assign(probe.path, std::move(entry));
                saveCache();
            }
            if (running) probe.process->kill();
            probe.result.deleteFile();
            iter = probes.erase(iter);
            ++scanDone;
        }
        while (probes.size() < 4 && !pending.empty()) {
            auto candidate = std::move(pending.front());
            pending.pop_front();
            candidate.result = File::getSpecialLocation(File::tempDirectory)
                                   .getChildFile("marfil-probe-" + Uuid().toString() + ".xml");
            StringArray arguments{probeRunner.getFullPathName(), candidate.factoryOnly ? "--scan-factory" : "--scan-plugin", candidate.format,
                                  candidate.path, candidate.result.getFullPathName()};
            candidate.process = std::make_unique<ChildProcess>();
            if (candidate.process->start(arguments, 0)) {
                candidate.deadline = now + (candidate.factoryOnly ? 16000. : 45000.);
                probes.push_back(std::move(candidate));
            } else {
                ++scanDone;
                recordFailure(candidate.path, "Could not start the scanner");
            }
        }
        if (pending.empty() && probes.empty()) {
            catalog.sort(KnownPluginList::sortAlphabetically, true);
            scanning = false;
            saveCache();
        }
    }

private:
    struct MidiSnapshot {
        std::atomic<uint32_t> pressed[4]{}, sounding[4]{};
    } keys;

    var failure(const String& message) {
        auto reply = object();
        set(reply, "error", message);
        return reply;
    }

    struct Probe {
        String path, format, stamp;
        File result;
        std::unique_ptr<ChildProcess> process;
        double deadline = 0.;
        bool factoryOnly = false;
    };

    static String moduleStamp(const String& path) {
        if (!File::isAbsolutePath(path)) return {};
        const File module(path);
        auto stamp = module.getLastModificationTime().toMilliseconds();
        if (module.isDirectory()) {
            for (const auto& entry : RangedDirectoryIterator(module.getChildFile("Contents"), true, "*", File::findFiles))
                stamp = jmax(stamp, entry.getFile().getLastModificationTime().toMilliseconds());
        }
        return String(stamp);
    }

    void catalogEntry(const XmlElement& entry) {
        for (const auto* child : entry.getChildIterator()) {
            PluginDescription description;
            if (!description.loadFromXml(*child) || !isPlayableInstrument(description)) continue;
            if (description.pluginFormatName == "VST3" && File::isAbsolutePath(description.fileOrIdentifier))
                description.fileOrIdentifier = vstModuleRoot(File(description.fileOrIdentifier)).getFullPathName();
            catalog.addType(description);
        }
    }

    static String instrumentKey(const PluginDescription& description) {
        if (description.uniqueId == 0) return description.createIdentifierString();
        return description.pluginFormatName + ":" + String::toHexString(description.uniqueId) + ":" + description.name;
    }

    std::vector<PluginDescription> visibleInstruments() {
        struct Candidate { PluginDescription plugin; int location, depth; };
        std::map<String, Candidate> unique;
        for (const auto& plugin : catalog.getTypes()) {
            int priority = int(folders.size()), depth = 0;
            if (File::isAbsolutePath(plugin.fileOrIdentifier)) {
                const File file(plugin.fileOrIdentifier);
                for (int i = 0; i < folders.size(); ++i)
                    if (File::isAbsolutePath(folders[i]) && file.isAChildOf(File(folders[i]))) {
                        priority = i;
                        break;
                    }
                const String path = plugin.fileOrIdentifier.replaceCharacter('\\', '/');
                depth = path.retainCharacters("/").length();
            }
            const auto key = instrumentKey(plugin);
            const auto existing = unique.find(key);
            if (existing != unique.end()) {
                const auto& old = existing->second;
                if (priority > old.location) continue;
                if (priority == old.location) {
                    const auto order = plugin.version.compareNatural(old.plugin.version);
                    if (order < 0 || (order == 0 && depth <= old.depth)) continue;
                }
            }
            unique.insert_or_assign(key, Candidate{plugin, priority, depth});
        }
        std::vector<PluginDescription> result;
        for (const auto& [key, candidate] : unique) result.push_back(candidate.plugin);
        std::sort(result.begin(), result.end(), [](const auto& a, const auto& b) {
            const auto name = a.name.compareNatural(b.name);
            return name == 0 ? a.pluginFormatName < b.pluginFormatName : name < 0;
        });
        return result;
    }

    var setInstrumentFavorite(const String& id, bool favorite) {
        for (const auto& plugin : catalog.getTypes()) {
            if (plugin.createIdentifierString() != id) continue;
            const auto key = instrumentKey(plugin);
            auto next = favorites;
            if (favorite) next.addIfNotAlreadyThere(key);
            else next.removeString(key);
            XmlElement xml("FAVORITES");
            for (const auto& item : next) xml.createNewChildElement("INSTRUMENT")->setAttribute("key", item);
            if (!xml.writeTo(settingsFile("favorite-instruments.xml")))
                return failure("Could not save favorites.");
            favorites = next;
            auto result = object();
            set(result, "favorite", favorite);
            return result;
        }
        return failure("Instrument is no longer in the catalog.");
    }

    var setInstrumentEnabled(const String& id, bool enabled) {
        for (const auto& plugin : catalog.getTypes()) {
            if (plugin.createIdentifierString() != id) continue;
            const auto key = instrumentKey(plugin);
            auto next = disabled;
            if (enabled) next.removeString(key);
            else next.addIfNotAlreadyThere(key);
            XmlElement xml("DISABLED");
            for (const auto& item : next) xml.createNewChildElement("INSTRUMENT")->setAttribute("key", item);
            if (!xml.writeTo(settingsFile("disabled-instruments.xml")))
                return failure("Could not save instrument availability.");
            disabled = next;
            auto result = object();
            set(result, "disabled", !enabled);
            return result;
        }
        return failure("Instrument is no longer in the catalog.");
    }

    FileSearchPath searchLocations(AudioPluginFormat& format) {
        FileSearchPath locations;
        if (format.getName() == "VST3")
            for (const auto& folder : folders)
                if (File::isAbsolutePath(folder) && File(folder).isDirectory()) locations.add(File(folder));
        locations.addPath(format.getDefaultLocationsToSearch());
       #if JUCE_WINDOWS
        if (format.getName() == "VST3") {
            const auto applicationPlugins = File::getSpecialLocation(File::currentExecutableFile).getSiblingFile("VST3");
            if (applicationPlugins.isDirectory()) locations.add(applicationPlugins);
            for (const auto* id : { &FOLDERID_ProgramFilesCommon, &FOLDERID_UserProgramFilesCommon }) {
                PWSTR path = nullptr;
                if (SUCCEEDED(SHGetKnownFolderPath(*id, KF_FLAG_DONT_VERIFY, nullptr, &path)) && path != nullptr)
                    locations.add(File(String(path)).getChildFile("VST3"));
                CoTaskMemFree(path);
            }
        }
       #endif
        locations.removeRedundantPaths();
        return locations;
    }

    void rebuildCatalog() {
        catalog.clear();
        failedModules.clear();
        scanDone = scanTotal = 0;
        for (auto* format : formats.getFormats()) {
            const auto name = format->getName();
            const auto locations = searchLocations(*format);
            for (const auto& [path, entry] : cache) {
                if (name != entry.getStringAttribute("format")) continue;
                if (name == "VST3") {
                    if (!File::isAbsolutePath(path)) continue;
                    const File file(path);
                    if (!file.exists() || !locations.isFileInPath(file, true)) continue;
                }
                ++scanDone;
                ++scanTotal;
                const auto issue = entry.getStringAttribute("error");
                if (issue.isNotEmpty()) recordFailure(path, issue);
                else catalogEntry(entry);
            }
        }
        catalog.sort(KnownPluginList::sortAlphabetically, true);
    }

    void saveCache() {
        XmlElement document("MARFIL_CATALOG");
        for (const auto& [path, entry] : cache)
            document.addChildElement(new XmlElement(entry));
        document.writeTo(settingsFile("plugin-catalog.xml"));
    }

    void cancelProbes() {
        for (auto& probe : probes) {
            if (probe.process->isRunning()) probe.process->kill();
            probe.result.deleteFile();
        }
        probes.clear();
    }

    void recordFailure(const String& path, const String& reason) {
        auto row = object();
        set(row, "path", path);
        set(row, "name", File::isAbsolutePath(path) ? File(path).getFileNameWithoutExtension() : path);
        set(row, "reason", reason);
        failedModules.add(row);
    }

    var scanReport() const {
        auto report = object();
        set(report, "modules", failedModules);
        return report;
    }

    void beginScan(bool force = false) {
        cancelProbes();
        pending.clear();
        catalog.clear();
        failedModules.clear();
        scanDone = scanTotal = 0;
        scanCancelled = false;
        StringArray pathsSeen;
       #if JUCE_WINDOWS
        constexpr bool ignorePathCase = true;
       #else
        constexpr bool ignorePathCase = false;
       #endif
        for (auto* format : formats.getFormats()) {
            auto name = format->getName();
            const auto locations = searchLocations(*format);
            auto candidates = format->searchPathsForPlugins(locations, true, true);
           #if JUCE_WINDOWS
            if (name == "VST3") {
                for (const auto& path : VST3::Hosting::Module::getModulePaths())
                    candidates.addIfNotAlreadyThere(String::fromUTF8(path.c_str()), true);
            }
           #endif
            for (const auto& candidatePath : candidates) {
                const auto path = name == "VST3" && File::isAbsolutePath(candidatePath)
                    ? vstModuleRoot(File(candidatePath)).getFullPathName() : candidatePath;
                if (path.isEmpty() || pathsSeen.contains(path, ignorePathCase)) continue;
                pathsSeen.add(path);
                ++scanTotal;
                const auto stamp = moduleStamp(path);
                const auto known = cache.find(path);
                if (known != cache.end() && known->second.getStringAttribute("stamp") == stamp
                    && known->second.getStringAttribute("format") == name
                    && known->second.getIntAttribute("classifier") == 2) {
                    const auto issue = known->second.getStringAttribute("error");
                    if (issue.isEmpty() && (!stamp.isEmpty() || !force)) {
                        catalogEntry(known->second);
                        ++scanDone;
                        continue;
                    }
                    if (issue.isNotEmpty() && !force) {
                        recordFailure(path, issue);
                        ++scanDone;
                        continue;
                    }
                }
                Probe candidate{path, name, stamp};
               #if JUCE_WINDOWS
                candidate.factoryOnly = name == "VST3";
               #endif
                pending.push_back(std::move(candidate));
            }
        }
        for (auto iter = cache.begin(); iter != cache.end();)
            if (!pathsSeen.contains(iter->first, ignorePathCase)) iter = cache.erase(iter);
            else ++iter;
        scanning = !pending.empty();
        catalog.sort(KnownPluginList::sortAlphabetically, true);
        if (!scanning) saveCache();
    }

    static File sessionDirectory() {
        const auto folder = settingsFile("folders.txt").getSiblingFile("Sessions");
        folder.createDirectory();
        return folder;
    }

    static File sessionFile(const String& name) {
        if (name.isEmpty() || name != File::createLegalFileName(name) || !name.endsWith(".xml"))
            return {};
        const auto file = sessionDirectory().getChildFile(name);
        return file.isSymbolicLink() ? File{} : file;
    }

    var setSessionFavorite(const String& name, bool favorite) {
        const auto file = sessionFile(name);
        if (file == File{}) return failure("Invalid session filename.");
        auto xml = XmlDocument::parse(file);
        if (!xml || !xml->hasTagName("SESSION")) return failure("Session could not be read.");
        xml->setAttribute("favorite", favorite);
        if (!xml->writeTo(file)) return failure("Could not update the session favorite.");
        rebuildSessions();
        return object();
    }

    var deleteSession(const String& name) {
        if (loading) return failure("Wait for the instrument to finish loading.");
        const auto file = sessionFile(name);
        if (file == File{}) return failure("Invalid session filename.");
        const auto xml = XmlDocument::parse(file);
        if (!xml || !xml->hasTagName("SESSION")) return failure("Session could not be read.");
        if (!file.deleteFile()) return failure("Could not delete the session.");
        if (activeSessionFile == name) {
            activeSessionFile.clear();
            session.clear();
        }
        rebuildSessions();
        return object();
    }

    void rememberSessionParameters() {
        savedSessionParameters.clear();
        if (instrument && activeSessionFile.isNotEmpty())
            for (const auto* parameter : instrument->getParameters())
                savedSessionParameters.push_back(parameter->getValue());
    }

    bool sessionParametersChanged() const {
        if (!instrument || activeSessionFile.isEmpty()) return false;
        const auto& parameters = instrument->getParameters();
        if (size_t(parameters.size()) != savedSessionParameters.size()) return true;
        return !std::equal(parameters.begin(), parameters.end(), savedSessionParameters.begin(),
                           [](const auto* parameter, float saved) { return parameter->getValue() == saved; });
    }

    var saveSession(String name, const var& controls) {
        name = name.trim();
        if (name.isEmpty() || instrument == nullptr) return failure("Name the session and load an instrument.");
        MemoryBlock state;
        {
            const std::scoped_lock lock(audioMutex);
            instrument->getStateInformation(state);
        }
        XmlElement xml("SESSION");
        xml.setAttribute("name", name);
        xml.setAttribute("state", state.toBase64Encoding());
        xml.setAttribute("controls", JSON::toString(controls, true));
        xml.addChildElement(active.createXml().release());
        const auto filename = File::createLegalFileName(name).substring(0, 100) + ".xml";
        const auto file = sessionFile(filename);
        if (file == File{}) return failure("Invalid session filename.");
        if (file.existsAsFile()) {
            const auto previous = XmlDocument::parse(file);
            if (!previous || previous->getStringAttribute("name") != name)
                return failure("That name maps to an existing session file. Choose a different name.");
            xml.setAttribute("favorite", previous->getBoolAttribute("favorite"));
        }
        if (!xml.writeTo(file)) return failure("Could not write the session.");
        session = name;
        activeSessionFile = filename;
        rememberSessionParameters();
        rebuildSessions();
        return object();
    }

    void rebuildSessions() {
        Array<var> sessions;
        for (const auto& file : sessionDirectory().findChildFiles(File::findFiles, false, "*.xml")) {
            if (file.isSymbolicLink()) continue;
            auto xml = XmlDocument::parse(file);
            if (!xml || !xml->hasTagName("SESSION")) continue;
            auto row = object();
            set(row, "id", file.getFileName());
            set(row, "name", xml->getStringAttribute("name"));
            set(row, "favorite", xml->getBoolAttribute("favorite"));
            if (const auto* desc = xml->getChildByName("PLUGIN")) {
                set(row, "maker", desc->getStringAttribute("name"));
                set(row, "format", desc->getStringAttribute("format"));
            }
            sessions.add(row);
        }
        sessionRows = var(sessions);
    }

    var status() {
        auto result = object();
        set(result, "scanning", scanning);
        set(result, "scanCancelled", scanCancelled);
        set(result, "failures", failedModules.size());
        set(result, "scanDone", scanDone);
        set(result, "scanTotal", scanTotal);
        set(result, "instrument", active.name);
        set(result, "instrumentId", instrument ? active.createIdentifierString() : String{});
        set(result, "session", session);
        set(result, "sessionDirty", sessionParametersChanged());
        set(result, "beat", int(beat.load()));
        set(result, "midi", int(activity.load()));
        set(result, "pitchBend", pitchBend.load());
        set(result, "velocitySample", int64(velocitySample.load(std::memory_order_relaxed)));
        set(result, "modWheel", modWheel.load());
        Array<var> physical, held, plugins, paths, meters;
        for (int i = 0; i < 4; ++i) {
            physical.add(int64(keys.pressed[i].load()));
            held.add(int64(keys.sounding[i].load()));
        }
        for (auto& level : peak) meters.add(level.exchange(0.0f));
        set(result, "pluginPeak", pluginPeak.exchange(0.0f));
        for (const auto& p : visibleInstruments()) {
            auto row = object();
            set(row, "id", p.createIdentifierString());
            set(row, "name", p.name);
            set(row, "maker", p.manufacturerName);
            set(row, "format", p.pluginFormatName);
            set(row, "disabled", disabled.contains(instrumentKey(p)));
            set(row, "favorite", favorites.contains(instrumentKey(p)));
            set(row, "path", p.fileOrIdentifier);
            plugins.add(row);
        }
        for (const auto& path : folders) if (path.isNotEmpty()) paths.add(path);
        set(result, "pressed", physical);
        set(result, "held", held);
        set(result, "meters", meters);
        set(result, "plugins", plugins);
        set(result, "folders", paths);
        set(result, "loading", loading);
        set(result, "loadCompletion", loadCompletion);
        loadCompletion = var{};
        set(result, "sessions", sessionRows);
        set(result, "audioError", error);
        set(result, "audioLoad", devices.getCpuUsage());
        set(result, "muted", muted.load());
        const auto now = Time::getMillisecondCounterHiRes();
        if (now - lastMemoryRead >= 500.) {
            slotMemory = instrument ? jmax(int64(0), privateMemoryBytes() - idleMemory) : 0;
            lastMemoryRead = now;
        }
        set(result, "slotMemory", instrument ? slotMemory : int64(0));
        set(result, "learned", learned.exchange(-1));
        return result;
    }

    var load(const String& id, const MemoryBlock& state, const String& sessionName, const var& controls,
             const String& sessionFilename = {}) {
        if (loading) return failure("Wait for the current instrument to load.");
        std::optional<PluginDescription> description;
        for (const auto& p : catalog.getTypes())
            if (p.createIdentifierString() == id) description = p;
        if (!description || !isPlayableInstrument(*description))
            return failure("Instrument unavailable. Scan for instruments and check its installation.");
        if (disabled.contains(instrumentKey(*description)))
            return failure(description->name + " is disabled. Enable it in the Instrument Browser.");
        for (auto* format : formats.getFormats()) {
            if (format->getName() != description->pluginFormatName
                || !format->requiresUnblockedMessageThreadDuringCreation(*description)) continue;
            const std::weak_ptr<int> lifetime = alive;
            loading = true;
            formats.createPluginInstanceAsync(*description, rate, block,
                [this, lifetime, desc = *description, state, sessionName, controls, sessionFilename]
                (std::unique_ptr<AudioPluginInstance> next, const String& why) {
                    if (lifetime.expired()) return;
                    loading = false;
                    if (!next) loadCompletion = failure(why.isNotEmpty() ? why : "Could not load this instrument.");
                    else loadCompletion = activate(std::move(next), desc, state, sessionName, controls, sessionFilename);
                });
            auto result = object();
            set(result, "pending", true);
            return result;
        }
        String why;
        auto next = formats.createPluginInstance(*description, rate, block, why);
        if (!next) return failure(why.isNotEmpty() ? why : "Could not load this instrument.");
        return activate(std::move(next), *description, state, sessionName, controls, sessionFilename);
    }

    var openEditor(const var& request) {
        if (!instrument) return failure("Load an instrument first.");
        if (!editor) {
            auto* component = instrument->createEditorIfNeeded();
            if (!component) return failure("This instrument does not provide an editor.");
            editor = std::make_unique<EditorWindow>(component);
        }
        editor->attachToDesktop();
        if (const auto* center = request["center"].getArray(); center && center->size() == 2) {
            const Point<int> point(roundToInt(double(center->getReference(0))),
                                   roundToInt(double(center->getReference(1))));
            if (const auto* display = Desktop::getInstance().getDisplays().getDisplayForPoint(point)) {
                const auto area = display->userArea;
                editor->setTopLeftPosition(
                    jlimit(area.getX(), jmax(area.getX(), area.getRight() - editor->getWidth()),
                           point.x - editor->getWidth() / 2),
                    jlimit(area.getY(), jmax(area.getY(), area.getBottom() - editor->getHeight()),
                           point.y - editor->getHeight() / 2));
            }
        }
       #if JUCE_MAC
        const auto fullscreen = bool(request["fullscreen"]);
        if (auto* peer = editor->getPeer())
            setMarfilEditorSpace(peer->getNativeHandle(), fullscreen);
        editor->setAlwaysOnTop(fullscreen);
        editor->setVisible(true);
        editor->toFront(true);
        if (auto* peer = editor->getPeer())
            orderMarfilEditorFront(peer->getNativeHandle());
       #else
        editor->setAlwaysOnTop(true);
        editor->setVisible(true);
        editor->toFront(true);
        Component::SafePointer<EditorWindow> window(editor.get());
        Timer::callAfterDelay(200, [window] {
            if (window != nullptr) {
                window->setAlwaysOnTop(false);
                if (window->isVisible()) window->toFront(true);
            }
        });
       #endif
        return object();
    }

    var activate(std::unique_ptr<AudioPluginInstance> next, const PluginDescription& description,
                 const MemoryBlock& state, const String& sessionName, const var& controls,
                 const String& sessionFilename) {
        if (!next->acceptsMidi() || next->getTotalNumOutputChannels() == 0)
            return failure(description.name + " does not accept MIDI and produce audio in this host.");
        // Preserve the native main bus and avoid reconfiguring instruments that expose their own routing.
        // Processing uses the full declared channel count and plays the first output pair.
        const auto sampleRate = rate;
        const auto bufferSize = block;
        next->setRateAndBufferSizeDetails(sampleRate, bufferSize);
        next->prepareToPlay(sampleRate, bufferSize);
        if (!state.isEmpty()) next->setStateInformation(state.getData(), int(state.getSize()));
        const auto nextChannels = jmax(2, jmax(next->getTotalNumInputChannels(), next->getTotalNumOutputChannels()));
        AudioBuffer<float> nextBuffer(nextChannels, bufferSize);
        editor.reset();
        {
            const std::scoped_lock lock(audioMutex);
            if (instrument) instrument->releaseResources();
            instrument = std::move(next);
            scratch = std::move(nextBuffer);
            clearKeys();
        }
        active = description;
        session = sessionName;
        activeSessionFile = sessionFilename;
        rememberSessionParameters();
        enqueue(MidiMessage::allSoundOff(1));
        auto result = object();
        set(result, "controls", controls);
        return result;
    }

    var deviceList() {
        auto result = object();
        Array<var> systems, outputs, inputs, rates, buffers, pairs;
        for (auto* type : devices.getAvailableDeviceTypes()) {
            type->scanForDevices();
            systems.add(type->getTypeName());
            if (type->getTypeName() == devices.getCurrentAudioDeviceType())
                for (const auto& name : type->getDeviceNames(false)) outputs.add(name);
        }
        for (const auto& info : MidiInput::getAvailableDevices()) {
            auto row = object();
            set(row, "id", info.identifier);
            set(row, "name", info.name);
            inputs.add(row);
        }
        if (auto* device = devices.getCurrentAudioDevice()) {
            for (int i = 0; i < device->getOutputChannelNames().size(); i += 2) pairs.add(i / 2);
            for (const auto value : device->getAvailableSampleRates()) rates.add(int(value));
            for (const auto value : device->getAvailableBufferSizes()) buffers.add(value);
        }
        const auto setup = devices.getAudioDeviceSetup();
        set(result, "systems", systems); set(result, "outputs", outputs);
        set(result, "inputs", inputs); set(result, "rates", rates); set(result, "buffers", buffers);
        set(result, "api", devices.getCurrentAudioDeviceType()); set(result, "output", setup.outputDeviceName);
        set(result, "rate", int(setup.sampleRate)); set(result, "buffer", setup.bufferSize);
        set(result, "pairs", pairs);
        set(result, "pair", jmax(0, setup.outputChannels.findNextSetBit(0) / 2));
        set(result, "level", outputLevel.load());
        set(result, "midiInput", midiId); set(result, "channel", midiChannel.load());
        return result;
    }

    var configureDevices(const var& request) {
        const auto previousType = devices.getCurrentAudioDeviceType();
        const auto previous = devices.getAudioDeviceSetup();
        const auto nextType = request["api"].toString();
        const auto name = request["output"].toString();
        const auto requestedRate = int(request["rate"]);
        const auto requestedBuffer = int(request["buffer"]);
        const auto previousPair = jmax(0, previous.outputChannels.findNextSetBit(0) / 2);
        const auto pair = jmax(0, int(request["pair"]));
        const bool changingType = nextType.isNotEmpty() && nextType != previousType;
        const bool changingDevice = name.isNotEmpty() && name != previous.outputDeviceName;
        const bool restart = changingType || changingDevice || requestedRate != previous.sampleRate
            || requestedBuffer != previous.bufferSize || pair != previousPair;
        if (restart) {
            // Keep the instance and editor alive, but quiesce the renderer before reopening the driver.
            devices.removeAudioCallback(this);
            if (changingType) devices.setCurrentAudioDeviceType(nextType, false);
            auto setup = devices.getAudioDeviceSetup();
            if (name.isNotEmpty()) setup.outputDeviceName = name;
            setup.sampleRate = requestedRate;
            setup.bufferSize = requestedBuffer;
            if (auto* device = devices.getCurrentAudioDevice();
                device != nullptr && setup.outputDeviceName == device->getName()) {
                const int channels = device->getOutputChannelNames().size();
                const int start = jlimit(0, jmax(0, (channels - 1) / 2), pair) * 2;
                setup.useDefaultOutputChannels = false;
                setup.outputChannels.clear();
                setup.outputChannels.setRange(start, jmin(2, jmax(1, channels - start)), true);
            } else {
                setup.useDefaultOutputChannels = true;
            }
            auto failed = devices.setAudioDeviceSetup(setup, true);
            if (failed.isEmpty() && requestedRate > 0
                && (devices.getCurrentAudioDevice() == nullptr
                    || std::abs(devices.getCurrentAudioDevice()->getCurrentSampleRate() - requestedRate) > 0.5)) {
                failed = "The device did not switch to " + String(requestedRate) + " Hz.";
            }
            if (failed.isNotEmpty()) {
                if (changingType) devices.setCurrentAudioDeviceType(previousType, false);
                const auto rollback = devices.setAudioDeviceSetup(previous, true);
                devices.addAudioCallback(this);
                if (rollback.isNotEmpty()) {
                    error = "Could not restore the previous audio setup: " + rollback;
                    return failure(failed + " " + error);
                }
                return failure(failed);
            }
            devices.addAudioCallback(this);
        }
        const auto nextMidi = request["midiInput"].toString();
        if (midiId != nextMidi) {
            if (midiId.isNotEmpty()) devices.setMidiInputDeviceEnabled(midiId, false);
            midiId = nextMidi;
            if (midiId.isNotEmpty()) devices.setMidiInputDeviceEnabled(midiId, true);
        }
        midiChannel = jlimit(0, 16, int(request["channel"]));
        outputLevel = jlimit(-48, 0, int(request["level"]));
        settingsFile("level.txt").replaceWithText(String(outputLevel.load()));
        if (auto state = devices.createStateXml()) state->writeTo(settingsFile("audio.xml"));
        settingsFile("midi.txt").replaceWithText(midiId.isEmpty() ? "none" : midiId);
        settingsFile("midi-channel.txt").replaceWithText(String(midiChannel.load()));
        error.clear();
        enqueue(MidiMessage::allSoundOff(1));
        return deviceList();
    }

    void enqueue(MidiMessage message) {
        message.setTimeStamp(Time::getMillisecondCounterHiRes() * 0.001);
        collector.addMessageToQueue(message);
    }

    void handleIncomingMidiMessage(MidiInput*, const MidiMessage& message) override {
        acceptMidi(message);
    }

public:
    void acceptMidi(const MidiMessage& message) {
        const auto channel = midiChannel.load();
        if (message.isSysEx() || (channel != 0 && !message.isForChannel(channel))) return;
        if (message.isController() && message.getControllerNumber() < 120 && learn.exchange(-1) >= 0)
            learned = message.getControllerNumber();
        auto timestamped = message;
        timestamped.setTimeStamp(Time::getMillisecondCounterHiRes() * 0.001);
        collector.addMessageToQueue(timestamped);
    }

private:
    void clearKeys() {
        for (auto& channel : pressed) channel.fill(false);
        for (auto& channel : sounding) channel.fill(false);
        for (auto& channel : mapped) channel.fill(-1);
        sustain.fill(false);
    }

    void prepare() {
        if (instrument) {
            instrument->setRateAndBufferSizeDetails(rate, block);
            instrument->prepareToPlay(rate, block);
        }
        const int count = instrument ? jmax(instrument->getTotalNumInputChannels(),
                                              instrument->getTotalNumOutputChannels()) : 0;
        scratch.setSize(jmax(2, count), block);
    }

    void audioDeviceAboutToStart(AudioIODevice* device) override {
        const std::scoped_lock lock(audioMutex);
        rate = device->getCurrentSampleRate();
        block = device->getCurrentBufferSizeSamples();
        collector.reset(rate);
        untilBeat = 0.0;
        sinceBeat = 0.0;
        midi.ensureSize(4096);
        transformed.ensureSize(4096);
        clearKeys();
        prepare();
        smoothedGain = gain.load();
        smoothedOutput = outputGain(outputLevel.load());
        gainSlew = 1.0f - std::exp(-200.0f / float(rate));
    }

    void audioDeviceStopped() override {
        const std::scoped_lock lock(audioMutex);
        if (instrument) instrument->releaseResources();
        clearKeys();
        publishKeys();
    }

    void publishKeys() {
        for (int word = 0; word < 4; ++word) {
            uint32_t physical = 0, held = 0;
            for (int bit = 0; bit < 32; ++bit)
                for (int channel = 0; channel < 16; ++channel) {
                    if (pressed[channel][word * 32 + bit]) physical |= uint32_t(1) << bit;
                    if (sounding[channel][word * 32 + bit]) held |= uint32_t(1) << bit;
                }
            keys.pressed[word] = physical;
            keys.sounding[word] = held;
        }
    }

    void processMidi(int count) {
        midi.clear();
        transformed.clear();
        collector.removeNextBlockOfMessages(midi, count);
        if (midi.isEmpty()) return;
        ++activity;
        for (const auto event : midi) {
            auto msg = event.getMessage();
            const int channel = msg.getChannel() - 1;
            if (channel < 0) continue;
            if (msg.isController() && msg.getControllerNumber() < 120) {
                const auto cc = msg.getControllerNumber();
                constexpr int targets[]{1, 64, 11};
                if (cc != 1) {
                    for (int i = 0; i < 3; ++i) if (cc == ccSource[i]) {
                        msg = MidiMessage::controllerEvent(channel + 1, targets[i], msg.getControllerValue());
                        break;
                    }
                }
            }
            if (msg.isPitchWheel()) pitchBend = msg.getPitchWheelValue() - 8192;
            if (msg.isController() && msg.getControllerNumber() == 1) modWheel = msg.getControllerValue();
            if (msg.isController() && msg.getControllerNumber() == 121) {
                pitchBend = 0;
                modWheel = 0;
            }
            if (msg.isAllSoundOff()) {
                clearKeys();
                for (int c = 1; c <= 16; ++c) {
                    transformed.addEvent(MidiMessage::controllerEvent(c, 64, 0), event.samplePosition);
                    transformed.addEvent(MidiMessage::allNotesOff(c), event.samplePosition);
                    transformed.addEvent(MidiMessage::allSoundOff(c), event.samplePosition);
                }
                continue;
            }
            if (msg.isAllNotesOff()) {
                pressed[channel].fill(false);
                sounding[channel].fill(false);
                mapped[channel].fill(-1);
            }
            if (msg.isSustainPedalOn()) sustain[channel] = true;
            if (msg.isSustainPedalOff()) {
                sustain[channel] = false;
                sounding[channel] = pressed[channel];
            }
            if (msg.isNoteOnOrOff()) {
                const int source = msg.getNoteNumber();
                auto& target = mapped[channel][source];
                if (msg.isNoteOn()) {
                    const auto next = source + transpose.load();
                    if (next < 0 || next > 127) continue;
                    if (target >= 0) {
                        pressed[channel][target] = false;
                        transformed.addEvent(MidiMessage::noteOff(channel + 1, target), event.samplePosition);
                    }
                    target = next;
                    pressed[channel][target] = sounding[channel][target] = true;
                    const auto inputVelocity = msg.getVelocity();
                    const auto outputVelocity = velocityMap[inputVelocity];
                    // Include a sequence so consecutive notes at the same velocity refresh the indicator.
                    const auto sequence = (velocitySample.load(std::memory_order_relaxed) >> 14) + 1;
                    velocitySample.store((sequence << 14) | (uint32(inputVelocity) << 7)
                                         | uint32(outputVelocity), std::memory_order_relaxed);
                    // MIDI note-on with zero velocity is a note-off on a hosted instrument.
                    if (outputVelocity == 0) continue;
                    msg.setVelocity(float(outputVelocity) / 127.0f);
                } else {
                    if (target < 0) continue;
                    pressed[channel][target] = false;
                    if (!sustain[channel]) sounding[channel][target] = false;
                }
                msg.setNoteNumber(target);
                if (msg.isNoteOff()) target = -1;
            }
            transformed.addEvent(msg, event.samplePosition);
        }
        publishKeys();
    }

    static float outputGain(int level) {
        // Match the original standalone: the -12 dB position preserves the mixer's unity gain.
        return Decibels::decibelsToGain(float(level + 12));
    }

    static void publishPeak(std::atomic<float>& destination, float value) {
        auto previous = destination.load(std::memory_order_relaxed);
        while (previous < value
            && !destination.compare_exchange_weak(previous, value, std::memory_order_relaxed)) {}
    }

    void audioDeviceIOCallbackWithContext(const float* const*, int, float* const* output,
        int channels, int count, const AudioIODeviceCallbackContext&) override {
        for (int channel = 0; channel < channels; ++channel)
            if (output[channel]) FloatVectorOperations::clear(output[channel], count);
        const std::unique_lock lock(audioMutex, std::try_to_lock);
        if (!lock || count > scratch.getNumSamples()) return;
        AudioBuffer<float> audio(scratch.getArrayOfWritePointers(), scratch.getNumChannels(), count);
        audio.clear();
        processMidi(count);
        if (instrument) instrument->processBlock(audio, transformed);
        const auto targetGain = gain.load();
        const bool outputMuted = muted.load();
        const auto targetOutput = outputMuted ? 0.0f : outputGain(outputLevel.load());
        if (outputMuted) smoothedOutput = 0.0f;
        std::array<float, 2> outputPeaks{};
        float sourcePeak = 0.0f;
        const auto stereoWidth = width.load();
        const auto balance = pan.load();
        const bool mono = instrument && instrument->getTotalNumOutputChannels() == 1;
        const auto level = clickGain.load();
        const auto tempo = bpm.load();
        const bool metronome = click.load();
        for (int i = 0; i < count; ++i) {
            float pulse = 0;
            if (metronome) {
                if (untilBeat <= 0) {
                    untilBeat += rate * 60.0 / tempo;
                    sinceBeat = 0;
                    ++beat;
                }
                --untilBeat;
                const auto t = sinceBeat++ / rate;
                if (t < 0.035)
                    pulse = float(std::sin(2.0 * std::numbers::pi * 1650.0 * t) * std::exp(-130 * t)) * level * 0.36f;
            } else {
                untilBeat = 0.0;
            }
            const auto finite = [](float sample) { return std::isfinite(sample) ? sample : 0.0f; };
            const float left = finite(audio.getSample(0, i));
            const float right = mono ? left : finite(audio.getSample(1, i));
            sourcePeak = jmax(sourcePeak, std::abs(left), std::abs(right));
            const float mid = (left + right) * 0.5f;
            const float side = (left - right) * 0.5f * stereoWidth;
            smoothedGain += (targetGain - smoothedGain) * gainSlew;
            smoothedOutput += (targetOutput - smoothedOutput) * gainSlew;
            const float leftMix = ((mid + side) * (1.0f - jmax(0.0f, balance)) * smoothedGain + pulse) * smoothedOutput;
            const float rightMix = ((mid - side) * (1.0f + jmin(0.0f, balance)) * smoothedGain + pulse) * smoothedOutput;
            if (channels == 1) {
                const float mixed = (leftMix + rightMix) * 0.5f;
                outputPeaks[0] = outputPeaks[1] = jmax(outputPeaks[0], std::abs(mixed));
                if (output[0]) output[0][i] = jlimit(-1.0f, 1.0f, mixed);
            } else {
                outputPeaks[0] = jmax(outputPeaks[0], std::abs(leftMix));
                outputPeaks[1] = jmax(outputPeaks[1], std::abs(rightMix));
                if (channels > 0 && output[0]) output[0][i] = jlimit(-1.0f, 1.0f, leftMix);
                if (channels > 1 && output[1]) output[1][i] = jlimit(-1.0f, 1.0f, rightMix);
            }
        }
        publishPeak(peak[0], outputPeaks[0]);
        publishPeak(peak[1], outputPeaks[1]);
        publishPeak(pluginPeak, sourcePeak);
    }

    ScopedJuceInitialiser_GUI gui;
    AudioPluginFormatManager formats;
    AudioDeviceManager devices;
    KnownPluginList catalog;
    File probeRunner;
    std::deque<Probe> pending;
    std::vector<Probe> probes;
    std::map<String, XmlElement> cache;
    Array<var> failedModules;
    int scanTotal = 0, scanDone = 0;
    std::unique_ptr<AudioPluginInstance> instrument;
    std::unique_ptr<EditorWindow> editor;
    int64 idleMemory = 0, slotMemory = 0;
    double lastMemoryRead = 0.;
    PluginDescription active;
    String error, session, activeSessionFile, midiId;
    std::vector<float> savedSessionParameters;
    StringArray folders, disabled, favorites;
    var sessionRows, loadCompletion;
    bool loading = false;
    std::shared_ptr<int> alive = std::make_shared<int>(0);
    bool scanning = false, scanCancelled = false;

    std::mutex audioMutex;
    double rate = 48000.0, untilBeat = 0.0, sinceBeat = 0.0;
    int block = 512;
    AudioBuffer<float> scratch;
    MidiMessageCollector collector;
    MidiBuffer midi, transformed;
    std::array<std::array<bool, 128>, 16> pressed{}, sounding{};
    std::array<std::array<int, 128>, 16> mapped{};
    std::array<bool, 16> sustain{};
    std::array<uint8, 128> velocityMap = [] {
        std::array<uint8, 128> map{};
        for (size_t i = 0; i < map.size(); ++i) map[i] = uint8(i);
        return map;
    }();
    std::atomic<int> bpm{120}, transpose{0}, midiChannel{0};
    std::atomic<uint32_t> beat{0}, activity{0}, velocitySample{0};
    float smoothedGain = 1.0f, smoothedOutput = 1.0f, gainSlew = 0.004f;
    std::atomic<float> gain{1.0f}, clickGain{0.25f}, peak[2]{}, pluginPeak{0.0f};
    std::atomic<float> width{1.0f}, pan{0.0f};
    std::atomic<int> pitchBend{0}, modWheel{0};
    std::atomic<int> ccSource[3]{{1}, {64}, {11}};
    std::atomic<int> learn{-1}, learned{-1}, outputLevel{-12};
    std::atomic<bool> click{false}, muted{false};
};

} // namespace

#if defined(_WIN32)
#define MARFIL_EXPORT extern "C" __declspec(dllexport)
#else
#define MARFIL_EXPORT extern "C" __attribute__((visibility("default")))
#endif

MARFIL_EXPORT int marfil_probe(const char* formatName, const char* identifier, const char* resultPath) {
    try {
        ScopedJuceInitialiser_GUI gui;
       #if JUCE_MAC
        setMarfilAuxiliaryApplication();
       #endif
        AudioPluginFormatManager formats;
        formats.addDefaultFormats();
        for (auto* format : formats.getFormats()) {
            if (format->getName() != String::fromUTF8(formatName)) continue;
            OwnedArray<PluginDescription> found;
            const auto id = String::fromUTF8(identifier);
            PluginDescription description;
            description.fileOrIdentifier = id;
            if (format->requiresUnblockedMessageThreadDuringCreation(description)) {
                auto future = std::async(std::launch::async, [&] { format->findAllTypesForFile(found, id); });
                while (future.wait_for(std::chrono::milliseconds(0)) != std::future_status::ready)
                    MessageManager::getInstance()->runDispatchLoopUntil(20);
                future.get();
            } else {
                format->findAllTypesForFile(found, id);
            }
            XmlElement result("PLUGINS");
            for (const auto* description : found)
                writeScannedClass(result, *description, formats);
            return result.writeTo(File(String::fromUTF8(resultPath))) ? 0 : 1;
        }
    } catch (...) {}
    return 1;
}

MARFIL_EXPORT int marfil_probe_factory(const char* formatName, const char* identifier, const char* resultPath) {
   #if JUCE_WINDOWS
    try {
        if (String::fromUTF8(formatName) != "VST3") return 1;
        ScopedJuceInitialiser_GUI gui;
        const auto file = File(String::fromUTF8(identifier));
        AudioPluginFormatManager formats;
        formats.addDefaultFormats();
        std::string why;
        const auto module = VST3::Hosting::Module::create(file.getFullPathName().toStdString(), why);
        if (!module) return 1;
        const auto factory = module->getFactory();
        const auto vendor = String::fromUTF8(factory.info().vendor().c_str());
        XmlElement result("PLUGINS");
        for (const auto& cls : factory.classInfos()) {
            if (cls.category() != kVstAudioEffectClass) continue;
            const auto name = String::fromUTF8(cls.name().c_str()).trim();
            if (name.isEmpty()) continue;
            const auto& uid = cls.ID().data();
            const Steinberg::FUID fuid{uid};
            uint32 normalized = 0;
            for (auto word : {fuid.getLong1(), fuid.getLong2(), fuid.getLong3(), fuid.getLong4()})
                normalized = normalized * 31u + word;
            uint32 legacy = 0;
            for (const auto byte : uid) legacy = legacy * 31u + uint32(byte);
            PluginDescription desc;
            desc.name = desc.descriptiveName = name;
            desc.fileOrIdentifier = file.getFullPathName();
            desc.lastFileModTime = file.getLastModificationTime();
            desc.lastInfoUpdateTime = Time::getCurrentTime();
            desc.manufacturerName = cls.vendor().empty() ? vendor : String::fromUTF8(cls.vendor().c_str());
            desc.pluginFormatName = "VST3";
            desc.category = String::fromUTF8(cls.subCategoriesString().c_str());
            desc.version = String::fromUTF8(cls.version().c_str());
            desc.isInstrument = desc.category.containsIgnoreCase("Instrument");
            desc.deprecatedUid = int(legacy);
            desc.uniqueId = int(normalized);
            writeScannedClass(result, desc, formats);
        }
        return result.getFirstChildElement() != nullptr && result.writeTo(File(String::fromUTF8(resultPath))) ? 0 : 1;
    } catch (...) {}
   #else
    ignoreUnused(formatName, identifier, resultPath);
   #endif
    return 1;
}

MARFIL_EXPORT void* marfil_create() {
    try {
       #if JUCE_MAC
        setMarfilAuxiliaryApplication();
       #endif
        return new Host;
    }
    catch (...) { return nullptr; }
}
MARFIL_EXPORT void marfil_midi_input(void* host, const unsigned char* data, int size) {
    if (host == nullptr || data == nullptr || size < 2 || data[0] < 0x80 || data[0] >= 0xf0) return;
    if (size != MidiMessage::getMessageLengthFromFirstByte(data[0])) return;
    static_cast<Host*>(host)->acceptMidi(MidiMessage(data, size, 0.));
}
MARFIL_EXPORT void marfil_destroy(void* host) { delete static_cast<Host*>(host); }
MARFIL_EXPORT void marfil_tick(void* host) { static_cast<Host*>(host)->tick(); }
MARFIL_EXPORT void marfil_pump() { MessageManager::getInstance()->runDispatchLoopUntil(2); }
MARFIL_EXPORT const char* marfil_request(void* host, const char* json) {
    static thread_local std::string response;
    try {
        response = juce::JSON::toString(static_cast<Host*>(host)->request(juce::JSON::parse(json)), true).toStdString();
    } catch (const std::exception& error) {
        auto reply = object();
        set(reply, "error", String(error.what()));
        response = JSON::toString(reply, true).toStdString();
    }
    return response.c_str();
}
