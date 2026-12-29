package dev.strandis.controller

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import dev.strandis.controller.ui.StrandisApp

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as StrandisApplication
        setContent { StrandisApp(app) }
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) {
            val app = application as StrandisApplication
            app.controller.disconnect()
        }
    }
}
