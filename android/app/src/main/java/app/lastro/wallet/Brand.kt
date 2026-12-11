package app.lastro.wallet

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.cos

/** Identidade da Lastro: mesmas cores e o mesmo logotipo do app do Mac. */
object Brand {
    val abismo = Color(0xFF0B1220)
    val indigo = Color(0xFF5B6CFF)
    val mare = Color(0xFF19C6C8)
    val cobre = Color(0xFFF2A65A)
    val nevoa = Color(0xFFF0F2FA)

    fun gradient(size: Size, origin: Offset = Offset.Zero) =
        Brush.linearGradient(listOf(indigo, mare), origin, origin + Offset(size.width, size.height))
}

private val darkColors = darkColorScheme(
    primary = Color(0xFF9CA6FF), onPrimary = Brand.abismo, secondary = Brand.mare, onSecondary = Brand.abismo,
    tertiary = Brand.cobre, onTertiary = Brand.abismo,
    secondaryContainer = Color(0xFF9CA6FF).copy(alpha = 0.16f).compositeOver(Color(0xFF111A2C)), onSecondaryContainer = Color(0xFFE9ECF7),
    background = Brand.abismo, surface = Color(0xFF111A2C), surfaceVariant = Color(0xFF1A2540),
    surfaceContainer = Color(0xFF111A2C), surfaceContainerLow = Color(0xFF111A2C), surfaceContainerHigh = Color(0xFF1A2540), surfaceContainerHighest = Color(0xFF1A2540),
    onBackground = Color(0xFFE9ECF7), onSurface = Color(0xFFE9ECF7), onSurfaceVariant = Color(0xFF9AA5C4),
    error = Color(0xFFFF8588), onError = Brand.abismo, outline = Color(0xFF7582AD), outlineVariant = Color(0xFF34406A),
)
private val lightColors = lightColorScheme(
    primary = Color(0xFF3647E6), onPrimary = Color.White, secondary = Color(0xFF096769), tertiary = Color(0xFF86510E),
    secondaryContainer = Color(0xFF3647E6).copy(alpha = 0.12f).compositeOver(Color.White), onSecondaryContainer = Brand.abismo,
    background = Brand.nevoa, surface = Color.White, surfaceVariant = Color(0xFFE4E8F6),
    surfaceContainer = Color.White, surfaceContainerLow = Color.White, surfaceContainerHigh = Color(0xFFE4E8F6), surfaceContainerHighest = Color(0xFFE4E8F6),
    onBackground = Brand.abismo, onSurface = Brand.abismo, onSurfaceVariant = Color(0xFF4F5A78),
    error = Color(0xFFAD2328), onError = Color.White, outline = Color(0xFF6C7699), outlineVariant = Color(0xFFB9C1DC),
)

/**
 * Cores com significado (ver design/colors.md). Água é fundo e ação, cobre é valor, sinais só avisam estado.
 * As telas usam estes papéis, nunca uma cor solta.
 */
object Cor {
    val primaria @Composable get() = MaterialTheme.colorScheme.primary
    val secundario @Composable get() = MaterialTheme.colorScheme.onSurfaceVariant
    val perigo @Composable get() = MaterialTheme.colorScheme.error
    val destaque @Composable get() = MaterialTheme.colorScheme.tertiary
    val sucesso @Composable get() = if (isSystemInDarkTheme()) Color(0xFF59D68A) else Color(0xFF166A39)
    val aviso @Composable get() = if (isSystemInDarkTheme()) Color(0xFFF2D25C) else Color(0xFF7A5800)
    val testnet @Composable get() = if (isSystemInDarkTheme()) Color(0xFFC3A2FF) else Color(0xFF6638CC)
    /** Texto em cima de uma cor de estado cheia. */
    val sobreEstado @Composable get() = if (isSystemInDarkTheme()) Brand.abismo else Color.White
    /** Fundo suave de selos e faixas: a própria cor, bem diluída. */
    @Composable fun suave(color: Color) = color.copy(alpha = if (isSystemInDarkTheme()) 0.16f else 0.12f)
}

@Composable
fun LastroTheme(content: @Composable () -> Unit) {
    val colors = if (isSystemInDarkTheme()) darkColors else lightColors
    MaterialTheme(colorScheme = colors) {
        // Texto e ícones sem cor própria seguem o tema, mesmo fora de uma Surface.
        androidx.compose.runtime.CompositionLocalProvider(
            androidx.compose.material3.LocalContentColor provides colors.onBackground, content = content)
    }
}

/** Fundo com manchas de cor suaves, como no Mac. */
@Composable
fun Backdrop(modifier: Modifier = Modifier) {
    val dark = isSystemInDarkTheme()
    val base = MaterialTheme.colorScheme.background
    Canvas(modifier.fillMaxSize()) {
        drawRect(base)
        val alpha = if (dark) 0.20f else 0.18f
        fun blob(color: Color, center: Offset, radius: Float) = drawCircle(
            Brush.radialGradient(listOf(color.copy(alpha = alpha), Color.Transparent), center, radius), radius, center)
        blob(Brand.indigo, Offset(size.width * 0.1f, size.height * 0.05f), size.width * 0.9f)
        blob(Brand.mare, Offset(size.width * 1.0f, size.height * 0.4f), size.width * 0.8f)
        blob(Brand.cobre, Offset(size.width * 0.4f, size.height * 1.02f), size.width * 0.7f)
    }
}

/** Cartão translúcido com borda fina: o equivalente Android do cartão de vidro do Mac. */
@Composable
fun GlassCard(modifier: Modifier = Modifier, padding: Dp = 16.dp, content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(22.dp)
    val dark = isSystemInDarkTheme()
    Column(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.72f))
            .border(1.dp, if (dark) Color.White.copy(alpha = 0.12f) else Color.White, shape)
            .padding(padding),
        content = content,
    )
}

@Composable
fun SectionTitle(text: String) {
    Text(text.uppercase(), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 1.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp))
}

@Composable
fun Badge(text: String, color: Color) {
    Text(text, fontSize = 10.sp, fontWeight = FontWeight.SemiBold, color = color,
        modifier = Modifier.clip(RoundedCornerShape(50)).background(Cor.suave(color)).padding(horizontal = 8.dp, vertical = 3.dp))
}

// ---- logotipo: mesma geometria de WordmarkGeometry.swift (1 = diâmetro da marca, y para cima) ----

private const val W = 0.135f       // espessura do traço
private const val EMBRACE_GAP = 0.15f
private const val ASC = 1.42f      // altura das hastes altas
private const val GAP = 0.20f
private const val FOOT = 0.30f

private class Wordmark(val letters: Path, val markX: Float, val width: Float)

/** Constrói o logotipo para um diâmetro de marca `s` (em pixels). */
private fun wordmark(s: Float): Wordmark {
    val r = (1 - W) / 2
    val p = Path()
    fun pt(x: Float, y: Float) = Offset(x * s, (ASC - y) * s)
    fun moveTo(x: Float, y: Float) = pt(x, y).let { p.moveTo(it.x, it.y) }
    fun lineTo(x: Float, y: Float) = pt(x, y).let { p.lineTo(it.x, it.y) }
    // Ângulos como no original (graus, anti-horário, y para cima); o Compose usa horário com y para baixo.
    fun arc(cx: Float, cy: Float, rx: Float, ry: Float, start: Float, sweep: Float) =
        p.arcTo(Rect((cx - rx) * s, (ASC - cy - ry) * s, (cx + rx) * s, (ASC - cy + ry) * s), -start, -sweep, false)

    var x = 0f
    // l : haste alta com pé curvo
    moveTo(x + W / 2, ASC - W / 2)
    lineTo(x + W / 2, W / 2 + FOOT)
    arc(x + W / 2 + FOOT, W / 2 + FOOT, FOOT, FOOT, 180f, 82f)
    x += W + FOOT * 0.86f + GAP

    // a : anel + haste à direita
    val ax = x + W / 2 + r
    p.addOval(Rect((ax - r) * s, (ASC - 0.5f - r) * s, (ax + r) * s, (ASC - 0.5f + r) * s))
    moveTo(ax + r, 1 - W / 2)
    lineTo(ax + r, W / 2)
    x += 1 + GAP

    // s : dois arcos empilhados, um pouco alargados
    val q = (1 - W) / 4
    val stretch = 1.22f
    val sx = x + W / 2 + q * stretch
    val start = Offset(sx + q * stretch * cos(Math.toRadians(28.0)).toFloat(), W / 2 + 3 * q + q * kotlin.math.sin(Math.toRadians(28.0)).toFloat())
    moveTo(start.x, start.y)
    arc(sx, W / 2 + 3 * q, q * stretch, q, 28f, 242f)
    arc(sx, W / 2 + q, q * stretch, q, 90f, -242f)
    x += W + 2 * q * stretch + GAP

    // t : haste com pé curvo e travessão
    val tx = x + 0.20f
    moveTo(tx, 1.26f)
    lineTo(tx, W / 2 + FOOT)
    arc(tx + FOOT, W / 2 + FOOT, FOOT, FOOT, 180f, 82f)
    moveTo(x + W / 2, 1 - W / 2)
    lineTo(tx + 0.34f, 1 - W / 2)
    x = tx + 0.34f + W / 2 + GAP

    // r + o : a haste sobe até o meio do anel e o braço segue num arco que abraça a marca
    val embrace = 0.5f + EMBRACE_GAP + W / 2
    val stem = x + W / 2
    val cx = stem + embrace
    moveTo(stem, W / 2)
    lineTo(stem, 0.5f)
    arc(cx, 0.5f, embrace, embrace, 180f, -138f)

    val right = maxOf(cx + 0.5f, cx + embrace * cos(Math.toRadians(42.0)).toFloat() + W / 2)
    return Wordmark(p, cx - 0.5f, right)
}

/** A marca: anel com a metade de baixo cheia. */
private fun DrawScope.drawMark(topLeft: Offset, d: Float, strokeRatio: Float) {
    val stroke = d * strokeRatio
    val brush = Brand.gradient(Size(d, d), topLeft)
    drawCircle(brush, (d - stroke) / 2, topLeft + Offset(d / 2, d / 2), style = Stroke(stroke))
    val inset = stroke * 1.55f
    val clip = Path().apply { addOval(Rect(topLeft.x + inset, topLeft.y + inset, topLeft.x + d - inset, topLeft.y + d - inset)) }
    clipPath(clip) {
        translate(topLeft.x, topLeft.y) {
            val water = Path().apply {
                moveTo(0f, d * 0.50f)
                cubicTo(d * 0.30f, d * 0.38f, d * 0.66f, d * 0.60f, d, d * 0.46f)
                lineTo(d, d)
                lineTo(0f, d)
                close()
            }
            drawPath(water, Brand.gradient(Size(d, d)))
        }
    }
}

@Composable
fun BrandMark(size: Dp = 28.dp) {
    Canvas(Modifier.size(size)) { drawMark(Offset.Zero, this.size.minDimension, 0.105f) }
}

/** Logotipo "lastro" com o "r" abraçando a marca. `size` é o diâmetro da marca. */
@Composable
fun BrandLockup(size: Dp = 22.dp, color: Color = MaterialTheme.colorScheme.onBackground) {
    val ratio = remember { wordmark(1f).width }
    Canvas(Modifier.size(width = size * ratio, height = size * ASC)) {
        val s = size.toPx()
        val mark = wordmark(s)
        drawPath(mark.letters, color, style = Stroke(W * s, cap = StrokeCap.Round, join = StrokeJoin.Round))
        drawMark(Offset(mark.markX * s, (ASC - 1) * s), s, W)
    }
}

@Composable
fun EmptyState(title: String, detail: String) {
    Box(Modifier.fillMaxWidth().padding(32.dp)) {
        Column(horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth()) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            Text(detail, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.padding(top = 6.dp))
        }
    }
}
