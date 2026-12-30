import CoreHaptics
import UIKit

public enum Haptics {
    public static func tap(ms: Int32) -> Bool {
        let phone = CHHapticEngine.capabilitiesForHardware()
        guard phone.supportsHaptics else { return false }
        Task { @MainActor in
            UIImpactFeedbackGenerator(
                style: ms < 40 ? .light : .heavy
            ).impactOccurred()
        }
        return true
    }
}
