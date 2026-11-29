package io.github.blueokanna.crabforge

import android.content.Context
import android.system.Os
import io.flutter.embedding.android.FlutterActivity

class MainActivity : FlutterActivity() {
    private external fun initVerifier(context: Context)

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        Os.setenv("CRABFORGE_HOME", base.noBackupFilesDir.resolve("crabforge").absolutePath, true)
        System.loadLibrary("crabforge_bridge")
        initVerifier(base.applicationContext)
    }
}
