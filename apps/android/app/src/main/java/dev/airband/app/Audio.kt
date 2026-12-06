package dev.airband.app

import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioManager
import uniffi.airband_radio.SoundOutput
import uniffi.airband_radio.handsFreeRoute

/// Where the phone's sound goes now, in the core's words: whether that is hands free is the core's to say.
object Audio {
    fun handsFree(context: Context): Boolean {
        val am = context.getSystemService(AudioManager::class.java)
        val outputs = am.getDevices(AudioManager.GET_DEVICES_OUTPUTS).mapNotNull { output(it.type) }.distinct()
        return handsFreeRoute(outputs)
    }

    private fun output(type: Int): SoundOutput? = when (type) {
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> SoundOutput.PHONE_SPEAKER
        AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> SoundOutput.PHONE_EARPIECE
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_USB_HEADSET -> SoundOutput.WIRED_HEADPHONES
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET -> SoundOutput.BLUETOOTH
        AudioDeviceInfo.TYPE_BUS -> SoundOutput.CAR
        else -> null
    }
}
