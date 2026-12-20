package dev.gravionlabs.poimen.mobile

import android.app.Activity
import android.content.Intent
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

/**
 * Starts and stops [ConnectionService]; called by the Rust core only (`background.rs`), whose
 * side of the plugin refuses every command of the webview.
 */
@TauriPlugin
class BackgroundPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun start(invoke: Invoke) {
        try {
            ContextCompat.startForegroundService(activity, intent())
            invoke.resolve()
        } catch (e: Exception) {
            // Android refuses a start from the background; the app starts it when it opens.
            invoke.reject("the background service could not start")
        }
    }

    @Command
    fun stop(invoke: Invoke) {
        activity.stopService(intent())
        invoke.resolve()
    }

    private fun intent() = Intent(activity, ConnectionService::class.java)
}
