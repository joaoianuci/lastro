package app.lastro.wallet

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/** Ícones de traço fino do Lastro (24×24, linha de 1,5). */
object LIcons {
    private fun icon(name: String, data: String): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).addPath(
            pathData = addPathNodes(data), fill = null, stroke = SolidColor(Color.Black),
            strokeLineWidth = 1.5f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
        ).build()

    val Wallet = icon("wallet", "M4 7.5A2.5 2.5 0 0 1 6.5 5H17v3M4 7.5V17a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V10a2 2 0 0 0-2-2H6.5A2.5 2.5 0 0 1 4 7.5ZM16 13.5h.01")
    val Nfts = icon("nfts", "M4.5 4.5h6v6h-6zM13.5 4.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 13.5h6v6h-6z")
    val History = icon("history", "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18ZM12 7.5V12l3 2")
    val Settings = icon("settings", "M4 7h10M18 7h2M4 17h2M10 17h10M16 5v4M8 15v4")
    val Refresh = icon("refresh", "M20 12a8 8 0 1 1-2.6-5.9M20 4v4.5h-4.5")
    val ChevronDown = icon("chevron", "M7 10l5 5l5-5")
    val User = icon("user", "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18ZM12 7.5a3 3 0 1 0 0 6a3 3 0 0 0 0-6ZM6.3 18.5a6.5 6.5 0 0 1 11.4 0")
    val Check = icon("check", "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18ZM8 12.5l2.8 2.8L16 9.5")
    val Group = icon("group", "M9 4.5a3 3 0 1 0 0 6a3 3 0 0 0 0-6ZM3.5 19a5.5 5.5 0 0 1 11 0M16 5a2.5 2.5 0 0 1 0 5M17.5 14a4.5 4.5 0 0 1 3 4.5")
    val Warning = icon("warning", "M12 4L21 19.5H3ZM12 10v4.5M12 17.2h.01")
}
