// Written by ../../tools/multi.mjs from example/ and from the answers of frog: never by hand.
export const FACTS = {
 "main": {
  "en": "import haptics.{vibrate};\n\nfun save(name: String): String {\n    const felt = vibrate(20)\n    return if (felt) name + \" saved, with a tap\" else name + \" saved\"\n}\n\nprint(save(\"Lotus\"))",
  "fr": "import haptics.{vibrate};\n\nfun save(name: String): String {\n    const felt = vibrate(20)\n    return if (felt) name + \" enregistré, avec une vibration\" else name + \" enregistré\"\n}\n\nprint(save(\"Lotus\"))"
 },
 "haptics": "export abstract fun vibrate(ms: Int32): Bool\n\n@platform(ios)\nextern \"swift:Haptics\" fun tap(ms: Int32): Bool\n@platform(ios)\nexport fun vibrate(ms: Int32): Bool { return tap(ms) }\n\n@platform(android)\nextern \"kotlin:pond.Haptics\" fun buzz(ms: Int32): Bool\n@platform(android)\nexport fun vibrate(ms: Int32): Bool { return buzz(ms) }\n\n@platform(desktop, web)\nexport fun vibrate(ms: Int32): Bool { return false }",
 "swift": "import CoreHaptics\nimport UIKit\n\npublic enum Haptics {\n    public static func tap(ms: Int32) -> Bool {\n        let phone = CHHapticEngine.capabilitiesForHardware()\n        guard phone.supportsHaptics else { return false }\n        Task { @MainActor in\n            UIImpactFeedbackGenerator(\n                style: ms < 40 ? .light : .heavy\n            ).impactOccurred()\n        }\n        return true\n    }\n}",
 "kotlin": "package pond\n\nimport android.content.Context\nimport android.os.VibrationEffect\nimport android.os.Vibrator\n\nobject Haptics {\n    lateinit var context: Context // given by the application when it starts\n\n    @JvmStatic\n    fun buzz(ms: Int): Boolean {\n        val phone = context.getSystemService(Vibrator::class.java)\n        if (!phone.hasVibrator()) return false\n        phone.vibrate(VibrationEffect.createOneShot(\n            ms.toLong(), VibrationEffect.DEFAULT_AMPLITUDE))\n        return true\n    }\n}",
 "pad": "project pond {\n    include std\n    startup = \"main.flet\"\n    platforms desktop, mobile, web\n}",
 "says": {
  "ios": "OK main.flet (3 functions, 29 instructions)",
  "android": "OK main.flet (3 functions, 29 instructions)",
  "macos": "OK main.flet (2 functions, 25 instructions)",
  "windows": "OK main.flet (2 functions, 25 instructions)",
  "linux": "OK main.flet (2 functions, 25 instructions)",
  "web": "OK main.flet (2 functions, 25 instructions)"
 },
 "prints": {
  "en": "Lotus saved",
  "fr": "Lotus enregistré"
 },
 "lost": {
  "ios": "error FLET4122: 'vibrate' has no implementation for ios: add a variant '@platform(ios)', a per-platform file, or remove ios from the 'targets' or 'platforms' line (on ios).\n  --> haptics.flet:1:21\n  |\n1 | export abstract fun vibrate(ms: Int32): Bool\n  |                     ^^^^^^^",
  "android": "error FLET4122: 'vibrate' has no implementation for android: add a variant '@platform(android)', a per-platform file, or remove android from the 'targets' or 'platforms' line (on android).\n  --> haptics.flet:1:21\n  |\n1 | export abstract fun vibrate(ms: Int32): Bool\n  |                     ^^^^^^^"
 }
}
