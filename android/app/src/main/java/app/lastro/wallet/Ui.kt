package app.lastro.wallet

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.annotation.StringRes
import androidx.compose.material3.LocalTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.fragment.app.FragmentActivity
import coil.compose.AsyncImage
import kotlinx.coroutines.launch
import uniffi.lastro_core.ActionRequest
import uniffi.lastro_core.NftAsset
import uniffi.lastro_core.NftTransfer
import uniffi.lastro_core.PreparedTx
import uniffi.lastro_core.ResourceUsage
import uniffi.lastro_core.SignedTx
import uniffi.lastro_core.broadcastTransaction
import uniffi.lastro_core.isValidAccountName
import uniffi.lastro_core.nftAssets
import uniffi.lastro_core.nftImageUrl
import uniffi.lastro_core.nftTransfers
import uniffi.lastro_core.prepareTransaction
import uniffi.lastro_core.signTransactionWithKey
import java.text.DateFormat
import java.text.NumberFormat
import java.util.Date

private enum class Tab(@StringRes val title: Int) {
    Wallet(R.string.tab_wallet), Nfts(R.string.nfts), History(R.string.history), Multisig(R.string.tab_multisig), Settings(R.string.tab_settings)
}

/** Dados da rede (contas, ações, quantias, ids) sempre da esquerda para a direita, mesmo em árabe. */
@Composable
fun chainStyle(): TextStyle = LocalTextStyle.current.merge(TextStyle(textDirection = TextDirection.Ltr))

/** Uma transação a revisar: título e ações tipadas. */
data class TxRequest(val title: String, val actions: List<ActionRequest>)

fun copy(context: Context, text: String) {
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    clipboard.setPrimaryClip(ClipData.newPlainText("Lastro", text))
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LastroApp(model: AppModel, activity: FragmentActivity, startTab: String?) {
    var tab by remember { mutableStateOf(Tab.entries.firstOrNull { it.name.equals(startTab, true) } ?: Tab.Wallet) }
    var choosingAccount by remember { mutableStateOf(startTab == "accounts") }
    var addingAccount by remember { mutableStateOf(startTab == "add") }
    var importingAnchor by remember { mutableStateOf(startTab == "import") }
    var tx by remember { mutableStateOf<TxRequest?>(null) }
    val scope = rememberCoroutineScope()

    LaunchedEffect(model.account?.id) { model.refresh() }

    Box(Modifier.fillMaxSize()) {
        Backdrop()
        Scaffold(
            containerColor = Color.Transparent,
            topBar = {
                Row(Modifier.fillMaxWidth().statusBarsPadding().padding(start = 20.dp, end = 8.dp, top = 8.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    BrandLockup(size = 19.dp)
                    Spacer(Modifier.weight(1f))
                    model.account?.let { account ->
                        Row(Modifier.clip(RoundedCornerShape(50)).clickable { choosingAccount = true }
                            .padding(horizontal = 10.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Icon(LIcons.User, null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(22.dp))
                            Column(Modifier.padding(start = 6.dp)) {
                                Text(account.name, fontWeight = FontWeight.SemiBold, fontSize = 14.sp, style = chainStyle())
                                Text(model.networkOf(account)?.name ?: "?", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            Icon(LIcons.ChevronDown, stringResource(R.string.switch_account), modifier = Modifier.size(20.dp))
                        }
                    }
                    IconButton(onClick = { scope.launch { model.refresh() } }) { Icon(LIcons.Refresh, stringResource(R.string.refresh)) }
                }
            },
            bottomBar = {
                NavigationBar(containerColor = MaterialTheme.colorScheme.surface.copy(alpha = 0.85f)) {
                    val icons = listOf(LIcons.Wallet, LIcons.Nfts, LIcons.History, LIcons.Group, LIcons.Settings)
                    Tab.entries.forEachIndexed { index, item ->
                        NavigationBarItem(selected = tab == item, onClick = { tab = item },
                            icon = { Icon(icons[index], null) }, label = { TabLabel(stringResource(item.title)) },
                            colors = androidx.compose.material3.NavigationBarItemDefaults.colors(
                                selectedIconColor = MaterialTheme.colorScheme.primary, selectedTextColor = MaterialTheme.colorScheme.onSurface,
                                unselectedIconColor = MaterialTheme.colorScheme.onSurfaceVariant, unselectedTextColor = MaterialTheme.colorScheme.onSurfaceVariant,
                                indicatorColor = Cor.suave(Cor.primaria)))
                    }
                }
            },
        ) { padding ->
            Box(Modifier.padding(padding).fillMaxSize()) {
                AnimatedContent(tab, label = "aba", transitionSpec = {
                    (fadeIn(tween(240)) + scaleIn(spring(dampingRatio = 0.9f, stiffness = 380f), initialScale = 0.975f)) togetherWith fadeOut(tween(110))
                }) { current ->
                    when {
                        current == Tab.Settings -> SettingsScreen(model, { addingAccount = true }, { importingAnchor = true })
                        model.account == null -> Welcome({ addingAccount = true }, { importingAnchor = true })
                        current == Tab.Wallet -> WalletScreen(model) { tx = it }
                        current == Tab.Nfts -> NftScreen(model) { tx = it }
                        current == Tab.Multisig -> MultisigScreen(model, activity)
                        else -> HistoryScreen(model, null)
                    }
                }
            }
        }
    }

    if (choosingAccount) AccountSheet(model) { choosingAccount = false }
    if (addingAccount) AddAccountDialog(model) { addingAccount = false }
    AnimatedVisibility(importingAnchor,
        enter = slideInVertically(spring(dampingRatio = 0.86f, stiffness = 320f)) { it } + fadeIn(tween(180)),
        exit = slideOutVertically(tween(220)) { it } + fadeOut(tween(220))) {
        AnchorImportDialog(model) { importingAnchor = false }
    }
    tx?.let { request -> TransactionSheet(model, activity, request) { tx = null } }
    val link = IncomingLinks.pending.firstOrNull()
    AnimatedVisibility(link != null,
        enter = slideInVertically(spring(dampingRatio = 0.86f, stiffness = 320f)) { it } + fadeIn(tween(180)),
        exit = slideOutVertically(tween(220)) { it } + fadeOut(tween(220))) {
        val shown = remember { link }
        if (shown != null) androidx.compose.runtime.key(shown) {
            SigningRequestScreen(model, activity, shown) { IncomingLinks.pending.remove(shown) }
        }
    }
}

@Composable
private fun Welcome(onAdd: () -> Unit, onImport: () -> Unit) {
    Column(Modifier.fillMaxSize().padding(32.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        BrandLockup(size = 44.dp)
        Text(stringResource(R.string.welcome), textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(vertical = 22.dp))
        Button(onClick = onImport, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.anchor_import)) }
        OutlinedButton(onClick = onAdd, modifier = Modifier.fillMaxWidth().padding(top = 8.dp)) { Text(stringResource(R.string.add_account)) }
    }
}

@Composable
fun ErrorBanner(text: String) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(MaterialTheme.colorScheme.surface)
        .background(Cor.suave(Cor.perigo)).padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(LIcons.Warning, null, tint = Cor.perigo, modifier = Modifier.size(18.dp))
        Text(text, color = Cor.perigo, fontSize = 13.sp, modifier = Modifier.padding(start = 8.dp))
    }
}

// ---------------- Carteira ----------------

@Composable
private fun WalletScreen(model: AppModel, onTx: (TxRequest) -> Unit) {
    val account = model.account ?: return
    val network = model.network ?: return
    val context = LocalContext.current
    var sending by remember { mutableStateOf(false) }
    val canSign = model.canSign(account)

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        model.loadError?.let { ErrorBanner(it) }
        GlassCard(padding = 20.dp) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(account.name, fontWeight = FontWeight.SemiBold, style = chainStyle())
                if (canSign) Badge("@${account.permission}", MaterialTheme.colorScheme.primary)
                else Badge(stringResource(R.string.badge_read_only), Cor.secundario)
                if (network.isTestnet) Badge(stringResource(R.string.badge_testnet), Cor.testnet)
            }
            val balance = model.info?.coreBalance ?: model.balances.firstOrNull { it.endsWith(" ${network.symbol}") }
            Row(verticalAlignment = Alignment.Bottom, modifier = Modifier.padding(top = 14.dp, bottom = 14.dp)) {
                AnimatedContent(balance?.substringBefore(' ') ?: if (model.loading) "…" else "0", label = "saldo", transitionSpec = {
                    (fadeIn(tween(260)) + slideInVertically(spring(dampingRatio = 0.8f, stiffness = 300f)) { it / 3 }) togetherWith fadeOut(tween(120))
                }) { amount -> Text(amount, fontSize = 34.sp, fontWeight = FontWeight.Bold, maxLines = 1) }
                Text(network.symbol, color = Cor.destaque, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 8.dp, bottom = 5.dp))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { sending = true }, enabled = canSign) { Text(stringResource(R.string.send)) }
                FilledTonalButton(onClick = { copy(context, account.name) }) { Text(stringResource(R.string.copy_account)) }
            }
        }
        model.info?.let { info ->
            SectionTitle(stringResource(R.string.resources))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Gauge("CPU", info.cpu, "ms", 1000.0, Modifier.weight(1f))
                Gauge("NET", info.net, "KB", 1024.0, Modifier.weight(1f))
                Gauge("RAM", info.ram, "KB", 1024.0, Modifier.weight(1f))
            }
        }
        if (model.balances.isNotEmpty()) {
            SectionTitle(stringResource(R.string.tokens_in, network.tokenContract))
            GlassCard {
                model.balances.forEach { line ->
                    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
                        Text(line.substringAfter(' '), fontWeight = FontWeight.SemiBold)
                        Spacer(Modifier.weight(1f))
                        Text(line.substringBefore(' '), fontFamily = FontFamily.Monospace)
                    }
                }
            }
        }
    }
    if (sending) SendTokenDialog(account, network, model.info?.coreBalance ?: model.balances.firstOrNull { it.endsWith(" ${network.symbol}") },
        onDismiss = { sending = false }) { sending = false; onTx(it) }
}

@Composable
private fun Gauge(label: String, usage: ResourceUsage, unit: String, divisor: Double, modifier: Modifier) {
    val fraction = if (usage.max > 0) (usage.used.toFloat() / usage.max).coerceIn(0f, 1f) else 0f
    val shown by animateFloatAsState(fraction, spring(dampingRatio = 0.85f, stiffness = 90f), label = label)
    GlassCard(modifier, padding = 12.dp) {
        Text(label, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
        LinearProgressIndicator(progress = { shown }, modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
            color = if (fraction > 0.85f) Cor.perigo else if (fraction > 0.6f) Cor.aviso else Cor.primaria,
            trackColor = MaterialTheme.colorScheme.surfaceVariant)
        val locale = LocalConfiguration.current.locales[0]
        val number = remember(locale) { NumberFormat.getNumberInstance(locale).apply { minimumFractionDigits = 1; maximumFractionDigits = 1 } }
        Text(stringResource(R.string.gauge_usage, number.format(usage.used / divisor), number.format(usage.max / divisor), unit),
            fontSize = 10.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun SendTokenDialog(account: Account, network: Network, balance: String?, onDismiss: () -> Unit, onReview: (TxRequest) -> Unit) {
    var to by remember { mutableStateOf("") }
    var amount by remember { mutableStateOf("") }
    var memo by remember { mutableStateOf("") }
    val quantity = formatQuantity(amount, network.precision, network.symbol)
    val valid = isValidAccountName(to.trim()) && quantity != null
    val title = stringResource(R.string.send_symbol, network.symbol)
    LastroSheet(title, onDismiss,
        badge = { Badge(network.name.uppercase(), if (network.isTestnet) Cor.testnet else Cor.secundario) }) {
        SheetInfo(stringResource(R.string.from), account.authority, balance?.let { stringResource(R.string.balance_value, it) })
        SheetField(to, { to = it.lowercase().trim() }, stringResource(R.string.to_account))
        SheetField(amount, { amount = it }, stringResource(R.string.amount), KeyboardType.Decimal,
            supporting = quantity ?: pluralStringResource(R.plurals.decimals_hint, network.precision, network.precision),
            trailing = balance?.let { available ->
                { TextButton(onClick = { amount = available.substringBefore(' ') }) { Text(stringResource(R.string.max), fontSize = 12.sp, fontWeight = FontWeight.SemiBold) } }
            })
        SheetField(memo, { memo = it }, stringResource(R.string.memo_optional))
        PrimaryButton(stringResource(R.string.review), enabled = valid) {
            onReview(TxRequest(title, listOf(
                ActionRequest.TokenTransfer(network.tokenContract, account.name, to.trim(), quantity!!, memo))))
        }
        QuietButton(stringResource(R.string.cancel), onClick = onDismiss)
    }
}

// ---------------- Transação: revisar → assinar → transmitir ----------------

@Composable
fun ActionList(tx: PreparedTx) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        tx.actions.forEach { action ->
            GlassCard(padding = 14.dp) {
                if (action.contract.isEmpty() && action.action == "identity") {
                    Text(stringResource(R.string.identity_proof), fontWeight = FontWeight.Bold)
                    Text(stringResource(R.string.identity_proof_detail),
                        fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                } else Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("${action.contract}::${action.action}", fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold, style = chainStyle(), modifier = Modifier.weight(1f))
                    if (action.irreversible) Badge(stringResource(R.string.badge_irreversible), Cor.perigo)
                }
                action.fields.forEach { field ->
                    Row(Modifier.padding(top = 6.dp)) {
                        Text(field.name, color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 13.sp, modifier = Modifier.width(88.dp))
                        Text(field.value.ifEmpty { "—" }, fontFamily = FontFamily.Monospace, fontSize = 13.sp, style = chainStyle())
                    }
                }
                Text(stringResource(R.string.authorized_by, action.authorization), fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp))
            }
        }
        if (!tx.expiration.startsWith("1970")) Text(stringResource(R.string.expires_at, tx.expiration), fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TransactionSheet(model: AppModel, activity: FragmentActivity, request: TxRequest, onClose: () -> Unit) {
    val account = model.account ?: return
    val network = model.network ?: return
    val scope = rememberCoroutineScope()
    var prepared by remember { mutableStateOf<PreparedTx?>(null) }
    var signed by remember { mutableStateOf<SignedTx?>(null) }
    var doneId by remember { mutableStateOf<String?>(null) }
    var working by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var proposing by remember { mutableStateOf(false) }

    LaunchedEffect(request) {
        try {
            prepared = core { prepareTransaction(network.node, network.chainId, account.name, account.permission, request.actions, 120u) }
        } catch (e: Exception) {
            error = message(activity, e)
        }
    }

    ModalBottomSheet(onDismissRequest = { if (!working) onClose() }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().navigationBarsPadding().animateContentSize(spring(dampingRatio = 0.9f, stiffness = 320f)).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(request.title, style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                Badge(network.name.uppercase(), if (network.isTestnet) Cor.testnet else Cor.secundario)
            }
            val id = doneId
            val tx = prepared
            when {
                id != null -> {
                    Column(Modifier.fillMaxWidth().padding(vertical = 16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(LIcons.Check, null, tint = Cor.sucesso, modifier = Modifier.size(52.dp))
                        Text(stringResource(R.string.broadcasted), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                        Text(id, fontFamily = FontFamily.Monospace, fontSize = 11.sp, textAlign = TextAlign.Center, style = chainStyle(),
                            color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp))
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { copy(activity, id) }, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.copy_id)) }
                        Button(onClick = onClose, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.done)) }
                    }
                }
                tx == null -> if (error == null) Row(Modifier.fillMaxWidth().padding(24.dp), horizontalArrangement = Arrangement.Center) {
                    CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
                    Text(stringResource(R.string.building_tx), modifier = Modifier.padding(start = 10.dp))
                }
                else -> {
                    if (signed != null) Text(stringResource(R.string.signed_not_broadcast), fontWeight = FontWeight.SemiBold)
                    ActionList(tx)
                }
            }
            error?.let { ErrorBanner(it) }
            if (id == null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = onClose, enabled = !working, modifier = Modifier.weight(1f)) {
                    Text(stringResource(if (signed == null) R.string.cancel else R.string.dont_broadcast))
                }
                val signedTx = signed
                if (tx != null && signedTx == null) {
                    OutlinedButton(onClick = { proposing = true }, enabled = !working, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.msig_propose)) }
                    Button(enabled = !working && model.canSign(account), modifier = Modifier.weight(1f), onClick = {
                        scope.launch {
                            working = true
                            error = null
                            try {
                                val publicKey = account.publicKey ?: throw VaultException(activity.getString(R.string.error_watch_only))
                                val key = Vault.unwrap(activity, publicKey, activity.getString(R.string.biometric_sign_as, account.authority))
                                signed = try {
                                    core { signTransactionWithKey(tx, key, publicKey) }
                                } finally {
                                    key.fill(0)
                                }
                            } catch (e: Exception) {
                                error = message(activity, e)
                                model.vaultVersion++
                            }
                            working = false
                        }
                    }) { Text(stringResource(R.string.sign)) }
                } else if (signedTx != null) {
                    Button(enabled = !working, modifier = Modifier.weight(1f), onClick = {
                        scope.launch {
                            working = true
                            error = null
                            try {
                                doneId = core { broadcastTransaction(network.node, signedTx) }
                                model.refresh()
                            } catch (e: Exception) {
                                error = message(activity, e)
                            }
                            working = false
                        }
                    }) { Text(stringResource(R.string.broadcast)) }
                }
            }
        }
    }
    if (proposing) NewProposalSheet(model, activity, request.actions) { proposing = false; onClose() }
}

// ---------------- NFTs ----------------

@Composable
private fun NftImage(asset: NftAsset, template: String, modifier: Modifier) {
    val url = remember(asset.image, template) { nftImageUrl(asset.image, template) }
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
        if (url != null) AsyncImage(url, asset.name, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
        else Text(stringResource(R.string.no_image), fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun NftScreen(model: AppModel, onTx: (TxRequest) -> Unit) {
    val account = model.account ?: return
    val network = model.network ?: return
    var assets by remember { mutableStateOf<List<NftAsset>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var search by remember { mutableStateOf("") }
    var selected by remember { mutableStateOf(setOf<String>()) }
    var sending by remember { mutableStateOf(false) }
    var burning by remember { mutableStateOf(false) }
    var historyOf by remember { mutableStateOf<NftAsset?>(null) }
    val canSign = model.canSign(account)
    val context = LocalContext.current

    LaunchedEffect(account.id, search) {
        error = null
        selected = emptySet()
        try {
            assets = core { nftAssets(network.atomicApi, account.name, null, search.trim().ifEmpty { null }, 1u, 100u) }
        } catch (e: Exception) {
            assets = emptyList()
            error = message(context, e)
        }
    }

    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(search, { search = it }, placeholder = { Text(stringResource(R.string.search_by_name)) }, singleLine = true,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), shape = RoundedCornerShape(50))
        error?.let { Box(Modifier.padding(horizontal = 16.dp)) { ErrorBanner(it) } }
        val list = assets
        when {
            list == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            list.isEmpty() && error == null -> EmptyState(stringResource(R.string.nfts_empty_title), stringResource(R.string.nfts_empty_detail_atomic))
            else -> LazyVerticalGrid(GridCells.Fixed(2), Modifier.weight(1f), contentPadding = PaddingValues(12.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                items(list, key = { it.assetId }) { asset ->
                    val isSelected = asset.assetId in selected
                    val shape = RoundedCornerShape(22.dp)
                    val scale by animateFloatAsState(if (isSelected) 0.955f else 1f, spring(dampingRatio = 0.55f, stiffness = 520f), label = "nft")
                    val ring by animateColorAsState(if (isSelected) MaterialTheme.colorScheme.primary else Color.Transparent, label = "anel")
                    Column(Modifier.animateItem().graphicsLayer { scaleX = scale; scaleY = scale }.clip(shape)
                        .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.72f))
                        .border(2.dp, ring, shape)
                        .clickable { selected = if (isSelected) selected - asset.assetId else selected + asset.assetId }
                        .padding(8.dp)) {
                        NftImage(asset, network.imageTemplate, Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(14.dp)))
                        Text(asset.name.ifEmpty { "#${asset.assetId}" }, fontWeight = FontWeight.SemiBold, maxLines = 1,
                            overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp))
                        Row {
                            Text(asset.collection, fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, modifier = Modifier.weight(1f))
                            if (asset.mint.isNotEmpty()) Text("#${asset.mint}", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
        AnimatedVisibility(selected.isNotEmpty(),
            enter = slideInVertically(spring(dampingRatio = 0.8f, stiffness = 380f)) { it } + fadeIn(),
            exit = slideOutVertically(tween(160)) { it } + fadeOut(tween(160))) {
            Row(Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surface).padding(horizontal = 12.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Button(onClick = { sending = true }, enabled = canSign, modifier = Modifier.weight(1f)) { Text(stringResource(R.string.send_with_count, selected.size.coerceAtLeast(1))) }
                if (selected.size == 1) {
                    OutlinedButton(onClick = { historyOf = assets?.firstOrNull { it.assetId in selected } }) { Text(stringResource(R.string.history)) }
                    OutlinedButton(onClick = { burning = true }, enabled = canSign,
                        colors = ButtonDefaults.outlinedButtonColors(contentColor = Cor.perigo)) { Text(stringResource(R.string.burn)) }
                }
            }
        }
    }

    if (sending) {
        var to by remember { mutableStateOf("") }
        var memo by remember { mutableStateOf("") }
        val count = selected.size
        val txTitle = stringResource(R.string.send_nfts)
        LastroSheet(pluralStringResource(R.plurals.send_nfts_count, count, count), { sending = false },
            badge = { Badge(network.name.uppercase(), if (network.isTestnet) Cor.testnet else Cor.secundario) }) {
            SheetInfo(stringResource(R.string.from), account.authority, pluralStringResource(R.plurals.nft_count, count, count))
            SheetField(to, { to = it.lowercase().trim() }, stringResource(R.string.to_account_or_contract))
            SheetField(memo, { memo = it }, stringResource(R.string.memo_optional))
            PrimaryButton(stringResource(R.string.review), enabled = isValidAccountName(to.trim())) {
                val ids = selected.mapNotNull { it.toULongOrNull() }
                sending = false
                onTx(TxRequest(txTitle, listOf(ActionRequest.NftTransfer(account.name, to.trim(), ids, memo))))
            }
            QuietButton(stringResource(R.string.cancel)) { sending = false }
        }
    }
    if (burning) selected.firstOrNull()?.let { id ->
        val txTitle = stringResource(R.string.burn_nft)
        DangerSheet(stringResource(R.string.burn_nft_question), stringResource(R.string.burn_nft_detail, id),
            stringResource(R.string.review_burn), { burning = false }) {
            burning = false
            id.toULongOrNull()?.let { onTx(TxRequest(txTitle, listOf(ActionRequest.NftBurn(account.name, it)))) }
        }
    }
    historyOf?.let { asset ->
        ModalBottomSheet(onDismissRequest = { historyOf = null }) {
            Text(stringResource(R.string.history_of, asset.name.ifEmpty { "#${asset.assetId}" }), style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.padding(horizontal = 20.dp))
            Box(Modifier.navigationBarsPadding().height(480.dp)) { HistoryScreen(model, asset.assetId) }
        }
    }
}

// ---------------- Histórico de NFTs ----------------

@Composable
private fun HistoryScreen(model: AppModel, assetId: String?) {
    val account = model.account ?: return
    val network = model.network ?: return
    var transfers by remember { mutableStateOf<List<NftTransfer>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val context = LocalContext.current
    LaunchedEffect(account.id, assetId) {
        error = null
        try {
            transfers = core { nftTransfers(network.atomicApi, if (assetId == null) account.name else null, assetId, 1u, 50u) }
        } catch (e: Exception) {
            transfers = emptyList()
            error = message(context, e)
        }
    }
    val list = transfers
    val locale = LocalConfiguration.current.locales[0]
    val format = remember(locale) { DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT, locale) }
    when {
        list == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        error != null -> Box(Modifier.padding(16.dp)) { ErrorBanner(error!!) }
        list.isEmpty() -> EmptyState(stringResource(R.string.no_activity), stringResource(R.string.no_nft_transfers))
        else -> LazyColumn(contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(list, key = { it.transferId }) { t ->
                val outgoing = t.sender == account.name
                GlassCard(Modifier.animateItem(), padding = 12.dp) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        t.assets.firstOrNull()?.let {
                            NftImage(it, network.imageTemplate, Modifier.size(52.dp).clip(RoundedCornerShape(10.dp)))
                        }
                        Column(Modifier.padding(start = 10.dp).weight(1f)) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                                if (assetId == null) Badge(stringResource(if (outgoing) R.string.badge_sent else R.string.badge_received), if (outgoing) Cor.secundario else Cor.sucesso)
                                Text(t.assets.firstOrNull()?.name.orEmpty() + if (t.assets.size > 1) " +${t.assets.size - 1}" else "",
                                    fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            Text("${t.sender} → ${t.recipient}", fontFamily = FontFamily.Monospace, fontSize = 12.sp, style = chainStyle())
                            if (t.memo.isNotEmpty()) Text(t.memo, fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(format.format(Date(t.timestampMs)), fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
}

// ---------------- Contas ----------------

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AccountSheet(model: AppModel, onClose: () -> Unit) {
    var filter by remember { mutableStateOf("") }
    ModalBottomSheet(onDismissRequest = onClose, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        if (model.accounts.size > 8) OutlinedTextField(filter, { filter = it.lowercase() }, placeholder = { Text(stringResource(R.string.search_account)) },
            singleLine = true, shape = RoundedCornerShape(50), modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp))
        LazyColumn(Modifier.navigationBarsPadding(), contentPadding = PaddingValues(bottom = 16.dp)) {
            items(model.accounts.filter { filter.isEmpty() || it.name.contains(filter) }, key = { it.id }) { account ->
                Row(Modifier.fillMaxWidth().clickable { model.select(account.id); onClose() }.padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(account.authority, fontWeight = if (account.id == model.account?.id) FontWeight.Bold else FontWeight.Normal, style = chainStyle())
                        Text(model.networkOf(account)?.name ?: "?", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    if (!model.canSign(account)) Badge(stringResource(R.string.badge_read_only), MaterialTheme.colorScheme.onSurfaceVariant)
                    if (account.id == model.account?.id) Icon(LIcons.Check, null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(start = 8.dp))
                }
            }
        }
    }
}

@Composable
private fun SettingsScreen(model: AppModel, onAdd: () -> Unit, onImport: () -> Unit) {
    val context = LocalContext.current
    var deletingKeys by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SectionTitle(stringResource(R.string.section_accounts))
        GlassCard {
            val keys = model.vaultVersion.let { Vault.count(context) }
            Text(stringResource(R.string.accounts_and_keys,
                pluralStringResource(R.plurals.accounts_count, model.accounts.size, model.accounts.size),
                pluralStringResource(R.plurals.keys_stored, keys, keys)))
            // Em linha quando cabe; senão um embaixo do outro (alemão e russo são longos).
            @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(top = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = onImport) { Text(stringResource(R.string.anchor_import), maxLines = 1) }
                FilledTonalButton(onClick = onAdd) { Text(stringResource(R.string.add_account), maxLines = 1) }
            }
            model.account?.let { current ->
                TextButton(onClick = { model.remove(current) }) { Text(stringResource(R.string.remove_from_list, current.name)) }
            }
        }
        SectionTitle(stringResource(R.string.section_keys))
        GlassCard {
            Text(stringResource(R.string.keys_explainer),
                fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            TextButton(onClick = { deletingKeys = true }, colors = ButtonDefaults.textButtonColors(contentColor = Cor.perigo)) {
                Text(stringResource(R.string.delete_all_keys_button))
            }
        }
        SectionTitle(stringResource(R.string.networks))
        model.networks.forEach { network ->
            GlassCard(padding = 12.dp) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(network.name, fontWeight = FontWeight.SemiBold)
                    if (network.isTestnet) Badge(stringResource(R.string.badge_testnet), Cor.testnet)
                    if (network.id == model.network?.id && model.account != null) Badge(stringResource(R.string.badge_in_use), Cor.primaria)
                }
                Text(network.node, fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                Text(network.atomicApi, fontFamily = FontFamily.Monospace, fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Text("Lastro ${BuildConfig.VERSION_NAME}", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    if (deletingKeys) DangerSheet(stringResource(R.string.delete_keys_question),
        stringResource(R.string.delete_keys_detail),
        stringResource(R.string.delete_keys_confirm), { deletingKeys = false }) { model.deleteAllKeys(); deletingKeys = false }
}

@Composable
fun NetworkPicker(model: AppModel, selected: Network, onSelect: (Network) -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        model.networks.take(4).forEach { network ->
            val active = network.id == selected.id
            Text(network.name, fontSize = 12.sp, maxLines = 1,
                color = if (active) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.clip(RoundedCornerShape(50))
                    .background(if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant)
                    .clickable { onSelect(network) }.padding(horizontal = 10.dp, vertical = 6.dp))
        }
    }
}

/** Rótulo da barra inferior numa linha só: encolhe a fonte quando a palavra é longa ("Einstellungen"). */
@Composable
private fun TabLabel(text: String) {
    androidx.compose.foundation.layout.BoxWithConstraints {
        val measurer = androidx.compose.ui.text.rememberTextMeasurer()
        val max = constraints.maxWidth
        // Mede com o estilo real do rótulo (o item selecionado fica em negrito).
        val style = androidx.compose.material3.LocalTextStyle.current.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold)
        var size = 11f
        while (size > 8f && measurer.measure(text, style.copy(fontSize = size.sp), maxLines = 1).size.width > max) size -= 0.5f
        Text(text, fontSize = size.sp, maxLines = 1, softWrap = false)
    }
}
