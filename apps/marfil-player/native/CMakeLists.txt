cmake_minimum_required(VERSION 3.22)
project(MarfilPlayerHost LANGUAGES C CXX)

include(FetchContent)
FetchContent_Declare(JUCE
    GIT_REPOSITORY https://github.com/juce-framework/JUCE.git
    GIT_TAG d6181bde38d858c283c3b7bf699ce6340c050b5d)
FetchContent_MakeAvailable(JUCE)

add_library(marfil_host SHARED host.cpp)
if(APPLE)
    enable_language(OBJCXX)
    target_sources(marfil_host PRIVATE editor_space_mac.mm)
endif()
target_compile_features(marfil_host PRIVATE cxx_std_20)
target_compile_definitions(marfil_host PRIVATE JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0
    JUCE_PLUGINHOST_VST3=1 JUCE_PLUGINHOST_AU=$<BOOL:${APPLE}>
    JUCE_PLUGINHOST_VST=0 JUCE_MODAL_LOOPS_PERMITTED=1)
target_link_libraries(marfil_host PRIVATE juce::juce_audio_utils juce::juce_recommended_config_flags)
set_target_properties(marfil_host PROPERTIES CXX_VISIBILITY_PRESET hidden VISIBILITY_INLINES_HIDDEN YES)
install(TARGETS marfil_host RUNTIME DESTINATION . COMPONENT MarfilRuntime LIBRARY DESTINATION . COMPONENT MarfilRuntime)

if(WIN32)
    option(MARFIL_ASIO "Enable ASIO drivers" ON)
    if(MARFIL_ASIO)
        FetchContent_Declare(asio
            GIT_REPOSITORY https://github.com/audiosdk/asio.git
            GIT_TAG 496a0765b8bb9c26f764f22f9a9712a937177db2)
        FetchContent_MakeAvailable(asio)
        target_compile_definitions(marfil_host PRIVATE JUCE_ASIO=1)
        target_include_directories(marfil_host PRIVATE "${asio_SOURCE_DIR}/common")
    endif()
endif()


if(WIN32)
    set(vst3_sdk "${JUCE_SOURCE_DIR}/modules/juce_audio_processors/format_types/VST3_SDK")
    target_include_directories(marfil_host PRIVATE "${vst3_sdk}")
    target_sources(marfil_host PRIVATE
        "${vst3_sdk}/public.sdk/source/vst/hosting/module.cpp"
        "${vst3_sdk}/public.sdk/source/vst/hosting/module_win32.cpp")
endif()
