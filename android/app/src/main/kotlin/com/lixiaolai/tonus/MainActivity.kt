package com.lixiaolai.tonus

import android.Manifest
import android.app.Application
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.lifecycle.AndroidViewModel
import com.lixiaolai.tonus.data.TonusStore
import com.lixiaolai.tonus.data.applyIntent
import com.lixiaolai.tonus.data.dispose
import com.lixiaolai.tonus.data.toggleMic
import com.lixiaolai.tonus.ui.TonusAppShell
import com.lixiaolai.tonus.ui.theme.TonusStudioColors
import com.lixiaolai.tonus.ui.theme.TonusTheme

class TonusViewModel(application: Application) : AndroidViewModel(application) {
    val store = TonusStore(application.applicationContext)

    override fun onCleared() {
        store.dispose()
        super.onCleared()
    }
}

class MainActivity : ComponentActivity() {
    private val viewModel: TonusViewModel by viewModels()

    private val micPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (granted) {
            viewModel.store.toggleMic()
        } else {
            viewModel.store.audioErrorMessage = "Microphone permission required for live tuning"
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.auto(TonusStudioColors.systemBarScrim, TonusStudioColors.systemBarScrim),
            navigationBarStyle = SystemBarStyle.auto(TonusStudioColors.systemBarScrim, TonusStudioColors.systemBarScrim),
        )
        val store = viewModel.store
        if (savedInstanceState == null) {
            store.applyIntent(intent)
        }

        setContent {
            LaunchedEffect(store.themeId) {
                val style = if (store.themeId.prefersDark) {
                    SystemBarStyle.dark(TonusStudioColors.systemBarScrim)
                } else {
                    SystemBarStyle.light(TonusStudioColors.systemBarScrim, TonusStudioColors.systemBarScrim)
                }
                enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
            }
            TonusTheme(
                themeId = store.themeId,
                dynamicColor = store.dynamicColor,
            ) {
                CompositionLocalProvider(
                    LocalLayoutDirection provides if (store.lang.isRtl) LayoutDirection.Rtl else LayoutDirection.Ltr
                ) {
                    TonusAppShell(
                        store = store,
                        onRequestMicPermission = {
                            micPermLauncher.launch(Manifest.permission.RECORD_AUDIO)
                        },
                    )
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        viewModel.store.applyIntent(intent)
    }
}
