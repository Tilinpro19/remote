package com.universalremote.presentation.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.universalremote.domain.model.ConnectionState
import com.universalremote.domain.model.DeviceProfile
import com.universalremote.domain.model.DeviceTransport
import com.universalremote.presentation.theme.CyberColors
import java.net.InetSocketAddress
import java.net.Socket
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Panel de Telemetría y Diagnóstico (Tactile Cyber-Remote): muestra latencia de ping TCP,
 * IP/puerto, huella TLS TOFU, dirección MAC/WoL y estado de emparejamiento en tipografía tabular.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TelemetryDiagnosticsSheet(
    activeDevice: DeviceProfile?,
    connectionState: ConnectionState,
    onDismiss: () -> Unit,
) {
    val lan = activeDevice?.transport as? DeviceTransport.Lan
    var pingMs by remember(lan?.host, lan?.port) { mutableStateOf<Long?>(null) }

    LaunchedEffect(lan?.host, lan?.port) {
        if (lan != null) {
            pingMs = measureTcpPingMs(lan.host, lan.port)
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = CyberColors.SurfaceElevation,
        contentColor = CyberColors.OnSurface,
        shape = RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "TELEMETRÍA Y DIAGNÓSTICO",
                    style = MaterialTheme.typography.labelLarge.copy(
                        color = CyberColors.LaserCyan,
                        letterSpacing = 1.2.sp,
                    ),
                )
                val badgeColor = when (connectionState) {
                    is ConnectionState.Connected -> CyberColors.EmeraldGreen
                    is ConnectionState.Connecting, is ConnectionState.Reconnecting -> CyberColors.LaserCyan
                    is ConnectionState.AwaitingPairing -> CyberColors.VioletNeon
                    else -> CyberColors.PowerRed
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(badgeColor.copy(alpha = 0.14f))
                        .border(1.dp, badgeColor.copy(alpha = 0.45f), RoundedCornerShape(999.dp))
                        .padding(horizontal = 10.dp, vertical = 4.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(6.dp)
                            .clip(CircleShape)
                            .background(badgeColor),
                    )
                    Text(
                        text = connectionState::class.simpleName?.uppercase() ?: "IDLE",
                        style = MaterialTheme.typography.labelSmall.copy(color = badgeColor),
                    )
                }
            }

            Surface(
                color = CyberColors.WellRecessed,
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, CyberColors.RimBorderBrush),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    DiagnosticRow("DISPOSITIVO", activeDevice?.name ?: "Ninguno")
                    DiagnosticRow("PROTOCOLO", activeDevice?.kind?.name ?: "—")
                    DiagnosticRow(
                        "ENDPOINT LAN",
                        if (lan != null) "${lan.host}:${lan.port}" else "IR / Local",
                        accent = CyberColors.LaserCyan,
                    )
                    DiagnosticRow(
                        "LATENCIA TCP",
                        pingMs?.let { "${it} ms" } ?: "—",
                        accent = if (pingMs != null && pingMs!! < 60) CyberColors.EmeraldGreen else CyberColors.OnSurface,
                    )
                    DiagnosticRow(
                        "EMPAREJAMIENTO",
                        when {
                            activeDevice == null -> "—"
                            activeDevice.pairingToken != null -> "Token cifrado activo"
                            else -> "Sin token guardado"
                        },
                        accent = if (activeDevice?.pairingToken != null) CyberColors.EmeraldGreen else CyberColors.VioletNeon,
                    )
                    DiagnosticRow(
                        "MAC / WOL",
                        activeDevice?.macAddress?.value ?: "Sin MAC aprendida",
                    )
                    DiagnosticRow(
                        "HUELLA TLS (TOFU)",
                        activeDevice?.pinnedCertificateSha256?.take(24)?.plus("…") ?: "No fijada",
                    )
                }
            }

            Spacer(modifier = Modifier.height(4.dp))
        }
    }
}

@Composable
private fun DiagnosticRow(
    label: String,
    value: String,
    accent: Color = CyberColors.OnSurface,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(
                color = CyberColors.OnSurfaceVariant,
                fontFamily = FontFamily.Monospace,
            ),
        )
        Text(
            text = value,
            style = MaterialTheme.typography.labelMedium.copy(
                color = accent,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold,
            ),
            maxLines = 1,
        )
    }
}

private suspend fun measureTcpPingMs(host: String, port: Int): Long? = withContext(Dispatchers.IO) {
    runCatching {
        val start = System.nanoTime()
        Socket().use { it.connect(InetSocketAddress(host, port), 1_500) }
        ((System.nanoTime() - start) / 1_000_000L).coerceAtLeast(1L)
    }.getOrNull()
}
