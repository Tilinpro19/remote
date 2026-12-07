package com.universalremote.presentation.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.universalremote.domain.model.RemoteCommand
import com.universalremote.presentation.theme.CyberColors
import com.universalremote.presentation.theme.CyberTheme

/** Superficie táctil: arrastrar mueve el puntero (o el D-pad), tocar hace clic. */
@Composable
fun TouchpadCard(onCommand: (RemoteCommand) -> Unit, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(18.dp)
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(220.dp)
            .background(CyberColors.WellRecessed, shape)
            .border(1.dp, CyberColors.accentRimBrush(CyberColors.LaserCyan), shape)
            .pointerInput(Unit) { detectTapGestures(onTap = { onCommand(RemoteCommand.TouchTap) }) }
            .pointerInput(Unit) {
                detectDragGestures { change, drag ->
                    change.consume()
                    onCommand(RemoteCommand.TouchDelta(drag.x, drag.y))
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.fillMaxSize().padding(14.dp)) {
            val tick = 10.dp.toPx()
            val stroke = 1.dp.toPx()
            val guideColor = CyberColors.OutlineVariant.copy(alpha = 0.35f)
            // Esquinas de referencia táctil
            drawLine(guideColor, Offset(0f, 0f), Offset(tick, 0f), stroke)
            drawLine(guideColor, Offset(0f, 0f), Offset(0f, tick), stroke)
            drawLine(guideColor, Offset(size.width, 0f), Offset(size.width - tick, 0f), stroke)
            drawLine(guideColor, Offset(size.width, 0f), Offset(size.width, tick), stroke)
            drawLine(guideColor, Offset(0f, size.height), Offset(tick, size.height), stroke)
            drawLine(guideColor, Offset(0f, size.height), Offset(0f, size.height - tick), stroke)
            drawLine(guideColor, Offset(size.width, size.height), Offset(size.width - tick, size.height), stroke)
            drawLine(guideColor, Offset(size.width, size.height), Offset(size.width, size.height - tick), stroke)
        }
        Text("Desliza para mover · Toca para clic", color = CyberColors.OnSurfaceVariant, fontSize = 12.sp)
    }
}

@Preview(showBackground = true, backgroundColor = 0xFF0A0E17)
@Composable
private fun TouchpadCardPreview() {
    CyberTheme {
        TouchpadCard(onCommand = {})
    }
}
