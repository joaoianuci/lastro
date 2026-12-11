package app.lastro.wallet

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.lastro_core.EsrInfo
import uniffi.lastro_core.EsrResolved
import uniffi.lastro_core.SignedTx
import uniffi.lastro_core.broadcastTransaction
import uniffi.lastro_core.esrComplete
import uniffi.lastro_core.esrInspect
import uniffi.lastro_core.esrReject
import uniffi.lastro_core.esrResolve
import uniffi.lastro_core.signTransactionWithKey

/** Links de assinatura (esr://) que chegaram de fora e esperam a decisão da pessoa. */
object IncomingLinks {
    val schemes = setOf("esr", "esr-anchor", "anchor", "web+esr")
    private const val MAX_LENGTH = 64 * 1024
    val pending = mutableStateListOf<String>()

    fun receive(intent: Intent?) {
        if (intent?.action != Intent.ACTION_VIEW) return
        val uri = intent.dataString ?: return
        val scheme = uri.substringBefore(':').lowercase()
        if (scheme !in schemes || uri.length > MAX_LENGTH) return
        // A Anchor também aceita anchor://; o conteúdo é o mesmo pedido.
        val normalized = if (scheme == "anchor") "esr:" + uri.substringAfter(':') else uri
        if (normalized !in pending && pending.size < 8) pending.add(normalized)
    }
}

private fun openWeb(activity: FragmentActivity, target: String?) {
    val uri = target?.let { runCatching { Uri.parse(it) }.getOrNull() } ?: return
    if (uri.scheme?.lowercase() != "https") return
    runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE)) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SigningRequestScreen(model: AppModel, activity: FragmentActivity, uri: String, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    var info by remember { mutableStateOf<EsrInfo?>(null) }
    var accountId by remember { mutableStateOf<String?>(null) }
    var resolved by remember { mutableStateOf<EsrResolved?>(null) }
    var signed by remember { mutableStateOf<SignedTx?>(null) }
    var broadcastId by remember { mutableStateOf<String?>(null) }
    var finished by remember { mutableStateOf(false) }
    var working by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var invalid by remember { mutableStateOf<String?>(null) }
    var choosing by remember { mutableStateOf(false) }

    val current = info
    val candidates = if (current == null) emptyList() else model.accounts.filter { account ->
        val network = model.networkOf(account)
        model.canSign(account) && network != null &&
            (current.chainIds.isEmpty() || current.chainIds.any { it.equals(network.chainId, true) })
    }
    val account = candidates.firstOrNull { it.id.toString() == accountId }
    val network = account?.let { model.networkOf(it) }

    fun leave() {
        onClose()
        // Veio de um site: volta para onde a pessoa estava.
        activity.moveTaskToBack(true)
    }

    fun decline() {
        if (signed == null) scope.launch { withContext(Dispatchers.IO) { runCatching { esrReject(uri) } } }
        leave()
    }

    LaunchedEffect(uri) {
        try {
            val read = core { esrInspect(uri) }
            info = read
            val options = model.accounts.filter { a ->
                val n = model.networkOf(a)
                model.canSign(a) && n != null && (read.chainIds.isEmpty() || read.chainIds.any { it.equals(n.chainId, true) })
            }
            val named = options.firstOrNull { it.name == read.actor && (read.permission.isEmpty() || it.permission == read.permission) }
            accountId = (named ?: options.firstOrNull { it.id == model.account?.id } ?: options.firstOrNull())?.id?.toString()
        } catch (e: Exception) {
            invalid = message(activity, e)
        }
    }

    // A revisão é sempre montada para a conta escolhida; trocar de conta refaz tudo.
    LaunchedEffect(accountId) {
        val chosen = account ?: return@LaunchedEffect
        val net = model.networkOf(chosen) ?: return@LaunchedEffect
        if (signed != null) return@LaunchedEffect
        resolved = null
        error = null
        try {
            resolved = core { esrResolve(uri, net.node, net.chainId, chosen.name, chosen.permission) }
        } catch (e: Exception) {
            error = message(activity, e)
        }
    }

    BackHandler { if (!working) { if (finished || invalid != null) leave() else decline() } }

    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Box(Modifier.fillMaxSize()) {
            Backdrop()
            Column(Modifier.fillMaxSize().systemBarsPadding().padding(horizontal = 20.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(if (current?.isIdentity == true) R.string.sign_in_to_site else R.string.signing_request),
                        style = MaterialTheme.typography.headlineSmall, modifier = Modifier.weight(1f))
                    network?.let { Badge(it.name.uppercase(), if (it.isTestnet) Cor.testnet else Cor.secundario) }
                }
                val problem = invalid
                when {
                    problem != null -> {
                        ErrorBanner(problem)
                        Box(Modifier.weight(1f))
                    }
                    finished -> Column(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(LIcons.Check, null, tint = Cor.sucesso, modifier = Modifier.size(60.dp))
                        Text(stringResource(if (current?.isIdentity == true) R.string.identity_confirmed else if (broadcastId == null) R.string.signature_delivered else R.string.broadcasted),
                            style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 10.dp))
                        broadcastId?.let {
                            Text(it, fontFamily = FontFamily.Monospace, fontSize = 11.sp, textAlign = TextAlign.Center, style = chainStyle(),
                                color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp))
                        }
                        Text(stringResource(R.string.back_to_site), color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp))
                    }
                    else -> {
                        if (current != null) {
                            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                if (current.app.isNotEmpty()) Text(stringResource(R.string.site_identifies_as, current.app), fontWeight = FontWeight.Medium)
                                Text(if (current.callbackHost.isEmpty()) stringResource(R.string.callback_unknown) else stringResource(R.string.callback_to, current.callbackHost))
                                Text(stringResource(R.string.request_external_warning),
                                    fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            if (candidates.isEmpty()) ErrorBanner(stringResource(R.string.no_account_for_request))
                            else GlassCard(Modifier.clickable(enabled = !working && signed == null && candidates.size > 1) { choosing = true }, padding = 12.dp) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Column(Modifier.weight(1f)) {
                                        Text(stringResource(R.string.sign_as), fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        Text(account?.authority ?: "—", fontWeight = FontWeight.SemiBold, style = chainStyle())
                                    }
                                    if (candidates.size > 1) Icon(LIcons.ChevronDown, stringResource(R.string.switch_account), modifier = Modifier.size(20.dp))
                                }
                            }
                        }
                        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).animateContentSize(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            val ready = resolved
                            ready?.warnings?.forEach { warning ->
                                GlassCard(padding = 12.dp) {
                                    Row {
                                        Icon(LIcons.Warning, null, tint = Cor.perigo, modifier = Modifier.size(18.dp))
                                        Text(warning, color = Cor.perigo, fontWeight = FontWeight.Medium, fontSize = 13.sp, modifier = Modifier.padding(start = 8.dp))
                                    }
                                }
                            }
                            if (ready != null) ActionList(ready.prepared)
                            else if (error == null && current != null && candidates.isNotEmpty()) Row(Modifier.fillMaxWidth().padding(28.dp), horizontalArrangement = Arrangement.Center) {
                                CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                                Text(stringResource(R.string.reading_request), color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 10.dp))
                            }
                        }
                        error?.let { ErrorBanner(it) }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (finished || invalid != null) {
                        Button(onClick = { leave() }, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.close)) }
                    } else {
                        OutlinedButton(onClick = { decline() }, enabled = !working, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.decline)) }
                        val ready = resolved
                        if (ready != null) Button(enabled = !working && account != null, modifier = Modifier.weight(1.4f), onClick = {
                            val signer = account ?: return@Button
                            val net = network ?: return@Button
                            val publicKey = signer.publicKey ?: return@Button
                            scope.launch {
                                working = true
                                error = null
                                try {
                                    if (signed == null) {
                                        val what = activity.getString(if (ready.isIdentity) R.string.biometric_sign_in_as else R.string.biometric_sign_as, signer.authority)
                                        val key = Vault.unwrap(activity, publicKey, what)
                                        signed = try {
                                            core { signTransactionWithKey(ready.prepared, key, publicKey) }
                                        } finally {
                                            key.fill(0)
                                        }
                                    }
                                    val done = signed!!
                                    if (ready.broadcast && !ready.isIdentity && broadcastId == null) {
                                        broadcastId = core { broadcastTransaction(net.node, done) }
                                    }
                                    val outcome = core { esrComplete(uri, done, signer.name, signer.permission) }
                                    finished = true
                                    openWeb(activity, outcome.openUrl)
                                    openWeb(activity, outcome.returnPath)
                                    if (broadcastId != null) model.refresh()
                                } catch (e: Exception) {
                                    error = message(activity, e)
                                    model.vaultVersion++
                                }
                                working = false
                            }
                        }) {
                            if (working) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = MaterialTheme.colorScheme.onPrimary)
                            else Text(stringResource(when {
                                signed != null -> R.string.try_again
                                ready.isIdentity -> R.string.sign_in
                                ready.broadcast -> R.string.sign_and_broadcast
                                else -> R.string.sign
                            }))
                        }
                    }
                }
            }
        }
    }

    if (choosing) {
        var filter by remember { mutableStateOf("") }
        ModalBottomSheet(onDismissRequest = { choosing = false }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
            if (candidates.size > 8) OutlinedTextField(filter, { filter = it.lowercase() }, placeholder = { Text(stringResource(R.string.search_account)) },
                singleLine = true, shape = RoundedCornerShape(50), modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp))
            LazyColumn(Modifier.navigationBarsPadding(), contentPadding = PaddingValues(bottom = 16.dp)) {
                items(candidates.filter { filter.isEmpty() || it.name.contains(filter) }, key = { it.id }) { option ->
                    Column(Modifier.fillMaxWidth().clickable { accountId = option.id.toString(); choosing = false }.padding(horizontal = 20.dp, vertical = 12.dp)) {
                        Text(option.authority, fontWeight = if (option.id.toString() == accountId) FontWeight.Bold else FontWeight.Normal, style = chainStyle())
                        Text(model.networkOf(option)?.name ?: "?", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
    }
}
