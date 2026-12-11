package app.lastro.wallet

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.launch
import uniffi.lastro_core.AnchorBackup
import uniffi.lastro_core.AnchorWallet
import uniffi.lastro_core.anchorBackupInspect
import uniffi.lastro_core.anchorBackupKeys
import uniffi.lastro_core.isValidAccountName
import uniffi.lastro_core.keyFromText

private const val MAX_BACKUP_BYTES = 5 * 1024 * 1024

@Composable
fun AddAccountDialog(model: AppModel, onClose: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var network by remember { mutableStateOf(model.network ?: model.networks.first()) }
    var name by remember { mutableStateOf("") }
    var permission by remember { mutableStateOf("active") }
    var privateKey by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var working by remember { mutableStateOf(false) }
    val valid = isValidAccountName(name.trim()) && isValidAccountName(permission.trim())

    LastroSheet(stringResource(R.string.add_account), { if (!working) onClose() }, subtitle = stringResource(R.string.add_account_subtitle)) {
        NetworkPicker(model, network) { network = it }
        SheetField(name, { name = it.lowercase().trim() }, stringResource(R.string.account_name))
        SheetField(permission, { permission = it.lowercase().trim() }, stringResource(R.string.permission))
        SheetField(privateKey, { privateKey = it.trim() }, stringResource(R.string.private_key_optional), secret = true,
            supporting = stringResource(R.string.private_key_blank_hint))
        error?.let { ErrorBanner(it) }
        PrimaryButton(stringResource(if (privateKey.isEmpty()) R.string.add_watch_only else R.string.add_and_store_key), enabled = valid && !working) {
            scope.launch {
                working = true
                error = null
                try {
                    var publicKey: String? = null
                    if (privateKey.isNotEmpty()) {
                        val secret = privateKey
                        privateKey = ""
                        val key = core { keyFromText(secret) }
                        publicKey = key.publicKey
                        core { Vault.store(context, key) }
                    }
                    model.add(Account(name = name.trim(), permission = permission.trim(), publicKey = publicKey, networkId = network.id))
                    onClose()
                } catch (e: Exception) {
                    error = message(context, e)
                }
                working = false
            }
        }
        QuietButton(stringResource(R.string.cancel), enabled = !working, onClick = onClose)
    }
}

/** Importa contas (e, com a senha, as chaves) de um arquivo de backup da Anchor. */
@Composable
fun AnchorImportDialog(model: AppModel, onClose: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var json by remember { mutableStateOf<String?>(null) }
    var backup by remember { mutableStateOf<AnchorBackup?>(null) }
    var chosen by remember { mutableStateOf(setOf<Int>()) }
    var password by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var working by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<String?>(null) }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            error = null
            try {
                val text = core {
                    context.contentResolver.openInputStream(uri)?.use { stream ->
                        // InputStream.readNBytes só existe a partir do Android 13; o minSdk é 30.
                        val bytes = java.io.ByteArrayOutputStream()
                        val buffer = ByteArray(64 * 1024)
                        while (bytes.size() <= MAX_BACKUP_BYTES) {
                            val read = stream.read(buffer)
                            if (read < 0) break
                            bytes.write(buffer, 0, read)
                        }
                        if (bytes.size() > MAX_BACKUP_BYTES) throw VaultException(context.getString(R.string.error_backup_too_large))
                        String(bytes.toByteArray(), Charsets.UTF_8)
                    } ?: throw VaultException(context.getString(R.string.error_cannot_read_file))
                }
                val inspected = core { anchorBackupInspect(text) }
                json = text
                backup = inspected
                chosen = inspected.wallets.indices.toSet()
            } catch (e: Exception) {
                error = message(context, e)
            }
        }
    }

    androidx.activity.compose.BackHandler { if (!working) onClose() }
    run {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.fillMaxSize().systemBarsPadding().imePadding().padding(horizontal = 20.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(R.string.anchor_import), style = MaterialTheme.typography.headlineSmall)
                val current = backup
                val done = result
                when {
                    done != null -> {
                        Text(done, modifier = Modifier.weight(1f))
                        Button(onClick = onClose, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.done)) }
                    }
                    current == null -> {
                        Text(stringResource(R.string.anchor_instructions_phone), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        error?.let { ErrorBanner(it) }
                        Column(Modifier.weight(1f)) {}
                        Button(onClick = { picker.launch(arrayOf("application/json", "text/plain", "*/*")) }, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.choose_backup_file)) }
                        OutlinedButton(onClick = onClose, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.cancel)) }
                    }
                    else -> {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(stringResource(R.string.selected_of_total, chosen.size, current.wallets.size), modifier = Modifier.weight(1f), fontWeight = FontWeight.SemiBold)
                            TextButton(onClick = { chosen = if (chosen.size == current.wallets.size) emptySet() else current.wallets.indices.toSet() }) {
                                Text(stringResource(if (chosen.size == current.wallets.size) R.string.unselect_all else R.string.select_all))
                            }
                        }
                        LazyColumn(Modifier.weight(1f)) {
                            itemsIndexed(current.wallets) { index, wallet ->
                                Row(Modifier.fillMaxWidth().clickable(enabled = !working) { chosen = if (index in chosen) chosen - index else chosen + index },
                                    verticalAlignment = Alignment.CenterVertically) {
                                    Checkbox(index in chosen, onCheckedChange = null, modifier = Modifier.padding(8.dp))
                                    Column(Modifier.weight(1f)) {
                                        Text("${wallet.account}@${wallet.authority}", style = chainStyle())
                                        Text(networkName(context, model, current, wallet), fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    if (!wallet.hasKey) Badge(stringResource(R.string.badge_read_only), MaterialTheme.colorScheme.onSurfaceVariant)
                                }
                            }
                        }
                        if (current.hasEncryptedKeys) OutlinedTextField(password, { password = it }, label = { Text(stringResource(R.string.anchor_password)) }, singleLine = true,
                            visualTransformation = PasswordVisualTransformation(), modifier = Modifier.fillMaxWidth(),
                            supportingText = { Text(stringResource(R.string.anchor_password_blank_hint)) })
                        error?.let { ErrorBanner(it) }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedButton(onClick = onClose, enabled = !working, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.cancel)) }
                            Button(enabled = !working && chosen.isNotEmpty(), modifier = Modifier.weight(1f), onClick = {
                                scope.launch {
                                    working = true
                                    error = null
                                    try {
                                        val wallets = chosen.sorted().map { current.wallets[it] }
                                        var stored = 0
                                        if (password.isNotEmpty()) {
                                            val secret = password
                                            val wanted = wallets.filter { it.hasKey }.map { it.publicKey }.filter { it.isNotEmpty() }.distinct()
                                            stored = core {
                                                // Todas as chaves são decifradas antes de gravar qualquer uma: senha errada não deixa nada pela metade.
                                                val keys = anchorBackupKeys(json!!, secret, wanted)
                                                keys.forEach { Vault.store(context, it) }
                                                keys.size
                                            }
                                            password = ""
                                        }
                                        val accounts = wallets.map { wallet ->
                                            val network = model.networks.firstOrNull { it.chainId.equals(wallet.chainId, true) }
                                                ?: current.networks.firstOrNull { it.chainId.equals(wallet.chainId, true) }?.let {
                                                    model.addNetwork(Network(name = it.name, chainId = it.chainId, node = it.node, atomicApi = "https://",
                                                        tokenContract = it.tokenContract, symbol = it.symbol, precision = it.precision.toInt(), isTestnet = it.testnet))
                                                }
                                                ?: throw VaultException(context.getString(R.string.error_backup_missing_network, wallet.account))
                                            Account(name = wallet.account, permission = wallet.authority,
                                                publicKey = wallet.publicKey.takeIf { Vault.has(context, it) }, networkId = network.id)
                                        }
                                        model.addAll(accounts)
                                        val res = context.resources
                                        result = context.getString(R.string.import_result,
                                            res.getQuantityString(R.plurals.accounts_imported, accounts.size, accounts.size),
                                            res.getQuantityString(R.plurals.keys_stored_on_phone, stored, stored)) +
                                            if (stored == 0) "\n\n" + context.getString(R.string.import_no_password_note) else ""
                                    } catch (e: Exception) {
                                        error = message(context, e)
                                    }
                                    working = false
                                }
                            }) { if (working) CircularProgressIndicator(Modifier.padding(2.dp), strokeWidth = 2.dp) else Text(stringResource(R.string.import_action)) }
                        }
                    }
                }
            }
        }
    }
}

private fun networkName(context: android.content.Context, model: AppModel, backup: AnchorBackup, wallet: AnchorWallet): String =
    model.networks.firstOrNull { it.chainId.equals(wallet.chainId, true) }?.name
        ?: backup.networks.firstOrNull { it.chainId.equals(wallet.chainId, true) }?.name
        ?: context.getString(R.string.unknown_network_short, wallet.chainId.take(8))
