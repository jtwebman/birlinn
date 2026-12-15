package dev.birlinn.lab

import android.os.Bundle
import android.system.Os
import dev.rune.RuneActivity

open class Host : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        Os.setenv("BIRLINN_LAB_FILES", filesDir.absolutePath, true)
        super.onCreate(savedInstanceState)
    }
}
