# Following an edit

Start in src/ui for input and drawing. The egui interface dispatches actions to the application state in app.rs. A document in doc.rs holds the current audio, selection and edit history. Shared ranges let revisions reuse unchanged samples. Test undo and redo across edit boundaries and after branching history.

Audio I/O starts in audio.rs. wave.rs, aiff.rs, flac.rs and mp3.rs implement format-specific paths. Check codecs.rs for decoder selection. The shared engine supplies offline processing and metering independently of the UI.

output.rs and mme.rs cover output backends. capture.rs handles recording. Follow rack.rs and rack/ for hosted effects. Keep file access and expensive preparation outside time-critical callbacks.

journal.rs and recovery.rs handle interrupted sessions. When changing save behavior, check for externally modified destinations as well as failed writes.
