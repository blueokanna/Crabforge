package io.github.blueokanna.crabforge

import android.content.Context
import io.flutter.embedding.android.FlutterActivity

class MainActivity : FlutterActivity() {
    private external fun initVerifier(context: Context, dataDirectory: String)

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        System.loadLibrary("crabforge_bridge")
        initVerifier(base.applicationContext, base.noBackupFilesDir.resolve("crabforge").absolutePath)
    }
}
