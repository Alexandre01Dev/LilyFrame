package pond

import android.content.Context
import android.os.VibrationEffect
import android.os.Vibrator

object Haptics {
    lateinit var context: Context // given by the application when it starts

    @JvmStatic
    fun buzz(ms: Int): Boolean {
        val phone = context.getSystemService(Vibrator::class.java)
        if (!phone.hasVibrator()) return false
        phone.vibrate(VibrationEffect.createOneShot(
            ms.toLong(), VibrationEffect.DEFAULT_AMPLITUDE))
        return true
    }
}
