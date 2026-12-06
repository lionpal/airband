package dev.airband.app

/// What wakes the phone in the Play Store's build: Google's push service (Firebase Cloud Messaging). Not wired
/// yet: the relay speaks only Apple's push service so far.
object Push {
    fun setUp(radio: Radio) {}
}
