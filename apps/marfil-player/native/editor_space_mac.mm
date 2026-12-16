#import <AppKit/AppKit.h>

void setMarfilAuxiliaryApplication() {
    [[NSApplication sharedApplication] setActivationPolicy:NSApplicationActivationPolicyAccessory];
}

void setMarfilEditorSpace(void* nativeView, bool fullscreen) {
    NSWindow* window = [static_cast<NSView*>(nativeView) window];
    auto behavior = window.collectionBehavior;
    auto fullscreenBehavior = NSWindowCollectionBehaviorFullScreenAuxiliary
                            | NSWindowCollectionBehaviorMoveToActiveSpace;
    if (@available(macOS 13.0, *))
        fullscreenBehavior |= NSWindowCollectionBehaviorCanJoinAllApplications;
    window.collectionBehavior = fullscreen ? behavior | fullscreenBehavior
                                           : behavior & ~fullscreenBehavior;
}

void orderMarfilEditorFront(void* nativeView) {
    NSWindow* window = [static_cast<NSView*>(nativeView) window];
    window.identifier = @"MarfilInstrumentEditor";
    window.excludedFromWindowsMenu = YES;
    static id closeShortcut = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown
        handler:^NSEvent* (NSEvent* event) {
            const auto modifiers = event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask;
            const bool escape = modifiers == 0 && [event.charactersIgnoringModifiers isEqualToString:@"\x1b"];
            const bool commandW = modifiers == NSEventModifierFlagCommand
                && [event.charactersIgnoringModifiers.lowercaseString isEqualToString:@"w"];
            if ((escape || commandW) && [event.window.identifier isEqualToString:@"MarfilInstrumentEditor"]) {
                [event.window performClose:nil];
                return nil;
            }
            return event;
        }];
    (void) closeShortcut;
    [window orderFrontRegardless];
}
