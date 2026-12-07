package com.universalremote.presentation.theme

import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color

object CyberColors {
    // Base Surfaces (Tactile obsidian & cold slate — DESIGN.md)
    val CanvasBase = Color(0xFF0B0F17)
    val SurfaceElevation = Color(0xFF131B26)
    val WellRecessed = Color(0xFF0D131C)
    val Surface = Color(0xFF0F131C)
    val SurfaceDim = Color(0xFF0F131C)
    val SurfaceBright = Color(0xFF353942)
    val SurfaceContainerLowest = Color(0xFF0A0E16)
    val SurfaceContainerLow = Color(0xFF181C24)
    val SurfaceContainer = Color(0xFF1C2028)
    val SurfaceContainerHigh = Color(0xFF262A33)
    val SurfaceContainerHighest = Color(0xFF31353E)

    // Foreground / Content
    val OnSurface = Color(0xFFDFE2EE)
    val OnSurfaceVariant = Color(0xFFBAC9CC)
    val InverseSurface = Color(0xFFDFE2EE)
    val InverseOnSurface = Color(0xFF2C3039)
    val Outline = Color(0xFF849396)
    val OutlineVariant = Color(0xFF3B494C)

    // Primary Accents (Cyan Beam)
    val Primary = Color(0xFFC3F5FF)
    val OnPrimary = Color(0xFF00363D)
    val PrimaryContainer = Color(0xFF00E5FF)
    val OnPrimaryContainer = Color(0xFF00626E)
    val PrimaryFixed = Color(0xFF9CF0FF)
    val PrimaryFixedDim = Color(0xFF00DAF3)
    val SurfaceTint = Color(0xFF00DAF3)

    // Secondary Accents (Electric Violet)
    val Secondary = Color(0xFFD0BCFF)
    val OnSecondary = Color(0xFF3C0091)
    val SecondaryContainer = Color(0xFF571BC1)
    val OnSecondaryContainer = Color(0xFFC4ABFF)
    val SecondaryFixed = Color(0xFFE9DDFF)
    val SecondaryFixedDim = Color(0xFFD0BCFF)

    // Tertiary Accents (Active Emerald)
    val Tertiary = Color(0xFFA8FFD2)
    val OnTertiary = Color(0xFF003824)
    val TertiaryContainer = Color(0xFF5BE9AD)
    val OnTertiaryContainer = Color(0xFF006645)
    val TertiaryFixed = Color(0xFF6FFBBE)
    val TertiaryFixedDim = Color(0xFF4EDEA3)

    // Error & Power (Precision Amber-Red / Infrared)
    val Error = Color(0xFFFFB4AB)
    val OnError = Color(0xFF690005)
    val ErrorContainer = Color(0xFF93000A)
    val OnErrorContainer = Color(0xFFFFDAD6)
    val PowerRed = Color(0xFFFF453A)
    val LaserCyan = Color(0xFF00E5FF)
    val EmeraldGreen = Color(0xFF10B981)
    val VioletNeon = Color(0xFF8B5CF6)

    // Streaming Brands & Color Keys
    val NetflixRed = Color(0xFFE50914)
    val YouTubeRed = Color(0xFFFF0000)
    val PrimeBlue = Color(0xFF00A8E1)
    val DisneyBlue = Color(0xFF2962FF)
    val SpotifyGreen = Color(0xFF1DB954)
    val TwitchPurple = Color(0xFF9146FF)

    val RemoteRed = Color(0xFFEF5350)
    val RemoteGreen = Color(0xFF66BB6A)
    val RemoteYellow = Color(0xFFFFCA28)
    val RemoteBlue = Color(0xFF42A5F5)

    // Precision Optic Glass: borde direccional 1px (rgba(255,255,255,0.18) -> 0.02)
    val RimBorderBrush: Brush = Brush.linearGradient(
        colors = listOf(
            Color.White.copy(alpha = 0.18f),
            Color.White.copy(alpha = 0.06f),
            Color.White.copy(alpha = 0.02f),
        ),
    )

    fun accentRimBrush(accent: Color): Brush = Brush.linearGradient(
        colors = listOf(
            accent.copy(alpha = 0.45f),
            accent.copy(alpha = 0.14f),
            Color.White.copy(alpha = 0.03f),
        ),
    )
}
