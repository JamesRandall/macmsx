import MetalKit
import SwiftUI
import UniformTypeIdentifiers

/// The monitor: the Metal view, taking the keyboard and dropped files.
struct ScreenView: NSViewRepresentable {
    let machine: Machine

    func makeNSView(context: Context) -> ScreenMTKView {
        let v = ScreenMTKView(frame: .zero, device: MTLCreateSystemDefaultDevice())
        v.colorPixelFormat = .bgra8Unorm
        v.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        v.preferredFramesPerSecond = 120
        v.machine = machine
        if let d = v.device, let r = Renderer(device: d, format: v.colorPixelFormat) {
            v.renderer = r
            v.delegate = r
        }
        v.registerForDraggedTypes([.fileURL])
        return v
    }
    func updateNSView(_ v: ScreenMTKView, context: Context) {}
}

final class ScreenMTKView: MTKView {
    var renderer: Renderer?
    weak var machine: Machine?

    override var acceptsFirstResponder: Bool { true }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        window?.makeFirstResponder(self)
        window?.acceptsMouseMovedEvents = true
        if let window { NotificationCenter.default.addObserver(self, selector: #selector(resigned), name: NSWindow.didResignKeyNotification, object: window) }
    }
    @objc private func resigned() { isCaptured = false; InputCenter.shared.releaseKeys() }
    override func resignFirstResponder() -> Bool { isCaptured = false; InputCenter.shared.releaseKeys(); return true }

    // MARK: The mouse

    /// The mouse is the MSX's, until it's released.
    var isCaptured = false {
        didSet {
            guard isCaptured != oldValue else { return }
            CGAssociateMouseAndMouseCursorPosition(isCaptured ? 0 : 1)
            if isCaptured { NSCursor.hide() } else { NSCursor.unhide() }
            machine?.mouseCaptured = isCaptured
            if isCaptured { machine?.say("The mouse is the MSX’s: ⌃⌘M gets it back") }
        }
    }
    private var hasMouse: Bool { machine?.isOn == true && AppSettings.shared.mousePort > 0 }

    override func mouseMoved(with e: NSEvent) { moved(e) }
    override func mouseDragged(with e: NSEvent) { moved(e) }
    override func rightMouseDragged(with e: NSEvent) { moved(e) }
    private func moved(_ e: NSEvent) { if isCaptured { InputCenter.shared.mouseMoved(dx: e.deltaX, dy: e.deltaY) } }
    private func press(_ b: Int) {
        window?.makeFirstResponder(self)
        guard hasMouse else { return }
        if !isCaptured { isCaptured = true; return }
        InputCenter.shared.mouse(b, down: true)
    }
    // (Control and a click is the right button, for those without one.)
    override func mouseDown(with e: NSEvent) { press(e.modifierFlags.contains(.control) ? 1 : 0) }
    override func mouseUp(with e: NSEvent) { for b in 0..<2 { InputCenter.shared.mouse(b, down: false) } }
    override func rightMouseDown(with e: NSEvent) { press(1) }
    override func rightMouseUp(with e: NSEvent) { InputCenter.shared.mouse(1, down: false) }

    // MARK: The keyboard

    override func keyDown(with e: NSEvent) {
        if e.modifierFlags.contains(.command) { return super.keyDown(with: e) }
        if !InputCenter.shared.keyDown(e.keyCode, characters: e.characters, plain: e.charactersIgnoringModifiers, modifiers: e.modifierFlags), !e.isARepeat { super.keyDown(with: e) }
    }
    override func keyUp(with e: NSEvent) { InputCenter.shared.keyUp(e.keyCode) }
    override func flagsChanged(with e: NSEvent) { InputCenter.shared.flags(e.keyCode, e.modifierFlags) }
    // (Edit ▸ Copy and Paste.)
    @objc func copy(_ sender: Any?) { machine?.copyText() }
    @objc func paste(_ sender: Any?) { machine?.paste() }

    private func dropped(_ i: NSDraggingInfo) -> URL? {
        (i.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL])?.first
    }
    override func draggingEntered(_ i: NSDraggingInfo) -> NSDragOperation { dropped(i).map(Machine.canOpen) == true ? .copy : [] }
    override func performDragOperation(_ i: NSDraggingInfo) -> Bool {
        guard let u = dropped(i) else { return false }
        machine?.open(u)
        return true
    }
}
