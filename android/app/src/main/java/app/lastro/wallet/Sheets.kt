package app.lastro.wallet

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Folha que sobe de baixo: o formato único de todo formulário e confirmação do Lastro. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LastroSheet(title: String, onDismiss: () -> Unit, subtitle: String? = null, badge: (@Composable () -> Unit)? = null,
                content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp), containerColor = MaterialTheme.colorScheme.surface,
        dragHandle = {
            Box(Modifier.padding(top = 10.dp, bottom = 8.dp).size(36.dp, 4.dp).clip(RoundedCornerShape(50))
                .background(MaterialTheme.colorScheme.outlineVariant))
        }) {
        Column(Modifier.fillMaxWidth().navigationBarsPadding().imePadding().verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp).padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(title, fontSize = 22.sp, fontWeight = FontWeight.SemiBold)
                    subtitle?.let { Text(it, fontSize = 13.sp, color = Cor.secundario, modifier = Modifier.padding(top = 2.dp)) }
                }
                badge?.invoke()
            }
            content()
        }
    }
}

/** Campo preenchido, sem borda até ganhar foco. */
@Composable
fun SheetField(value: String, onValueChange: (String) -> Unit, label: String, keyboardType: KeyboardType = KeyboardType.Text,
               secret: Boolean = false, supporting: String? = null, trailing: (@Composable () -> Unit)? = null) {
    val fill = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.6f)
    OutlinedTextField(value, onValueChange, label = { Text(label) }, singleLine = true, modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(16.dp), keyboardOptions = KeyboardOptions(keyboardType = keyboardType),
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        supportingText = supporting?.let { { Text(it) } }, trailingIcon = trailing,
        colors = OutlinedTextFieldDefaults.colors(unfocusedContainerColor = fill, focusedContainerColor = fill,
            unfocusedBorderColor = Color.Transparent))
}

/** Linha "rótulo — valor" dentro de um bloco suave: quem envia, saldo, o que será afetado. */
@Composable
fun SheetInfo(label: String, value: String, detail: String? = null) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.6f))
        .padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, fontSize = 11.sp, color = Cor.secundario)
            Text(value, fontWeight = FontWeight.SemiBold)
        }
        detail?.let { Text(it, fontSize = 13.sp, color = Cor.secundario) }
    }
}

@Composable
fun PrimaryButton(text: String, enabled: Boolean = true, danger: Boolean = false, onClick: () -> Unit) {
    Button(onClick, enabled = enabled, modifier = Modifier.fillMaxWidth().height(52.dp), shape = RoundedCornerShape(16.dp),
        colors = if (danger) ButtonDefaults.buttonColors(containerColor = Cor.perigo, contentColor = Cor.sobreEstado) else ButtonDefaults.buttonColors()) {
        Text(text, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
    }
}

@Composable
fun QuietButton(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    TextButton(onClick, enabled = enabled, modifier = Modifier.fillMaxWidth()) { Text(text, color = Cor.secundario) }
}

/** Confirmação de algo sem volta: explica, e só então oferece o botão vermelho. */
@Composable
fun DangerSheet(title: String, text: String, confirm: String, onDismiss: () -> Unit, onConfirm: () -> Unit) {
    LastroSheet(title, onDismiss, badge = { Badge(stringResource(R.string.badge_irreversible), Cor.perigo) }) {
        Text(text, color = Cor.secundario)
        PrimaryButton(confirm, danger = true, onClick = onConfirm)
        QuietButton(stringResource(R.string.cancel), onClick = onDismiss)
    }
}
