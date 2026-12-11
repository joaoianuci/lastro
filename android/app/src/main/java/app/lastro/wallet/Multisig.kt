package app.lastro.wallet

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.launch
import uniffi.lastro_core.ActionRequest
import uniffi.lastro_core.MsigAuthStatus
import uniffi.lastro_core.MsigInnerAction
import uniffi.lastro_core.MsigOp
import uniffi.lastro_core.MsigPlan
import uniffi.lastro_core.MsigPrepared
import uniffi.lastro_core.MsigProposal
import uniffi.lastro_core.MsigProposalRow
import uniffi.lastro_core.SignedTx
import uniffi.lastro_core.broadcastTransaction
import uniffi.lastro_core.isValidAccountName
import uniffi.lastro_core.msigPlan
import uniffi.lastro_core.msigPrepare
import uniffi.lastro_core.msigPreparePropose
import uniffi.lastro_core.msigProposal
import uniffi.lastro_core.msigProposals
import uniffi.lastro_core.msigRandomProposalName
import uniffi.lastro_core.signTransactionWithKey

// Propostas do eosio.msig (ver design/multisig.md). O que se revisa é a transação interna,
// decodificada dos mesmos bytes cujo hash vai no approve.

/** O que a folha de revisão vai montar: uma ação sobre proposta existente, ou um propose. */
class MsigRequest(
    val title: String,
    val op: MsigOp? = null,
    val expectedHash: String? = null,
    val propose: ((node: String, chain: String, actor: String, perm: String) -> MsigPrepared)? = null,
    /** Conta da wallet que assina (o proponente, no propose). `null` = a conta atual. */
    val signer: Account? = null,
)

private fun sha256Hex(hex: String): String? = runCatching {
    val bytes = ByteArray(hex.length / 2) { hex.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    java.security.MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
}.getOrNull()

@Composable
fun MultisigScreen(model: AppModel, activity: FragmentActivity) {
    val account = model.account ?: return
    val network = model.network ?: return
    val scope = rememberCoroutineScope()
    var proposer by remember(account.id) { mutableStateOf(account.name) }
    var openName by remember { mutableStateOf("") }
    var rows by remember { mutableStateOf(listOf<MsigProposalRow>()) }
    var plan by remember { mutableStateOf<MsigPlan?>(null) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var opened by remember { mutableStateOf<Pair<String, String>?>(null) }
    var creating by remember { mutableStateOf(false) }

    suspend fun load() {
        loading = true
        error = null
        val who = proposer.trim().lowercase()
        try {
            rows = core { msigProposals(network.node, who) }
        } catch (e: Exception) {
            rows = emptyList()
            error = message(activity, e)
        }
        loading = false
    }

    LaunchedEffect(account.id) {
        plan = runCatching { core { msigPlan(network.node, account.name, account.permission) } }.getOrNull()
        load()
    }

    opened?.let { (p, n) ->
        MsigDetail(model, activity, p, n) { opened = null }
        return
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        plan?.let { p ->
            if (p.threshold > 0u && p.keyWeight < p.threshold) GlassCard(padding = 14.dp) {
                Text(stringResource(R.string.msig_not_alone, p.authority), fontWeight = FontWeight.SemiBold, color = Cor.aviso)
                Text(if (p.canPropose) stringResource(R.string.msig_plan_hint_phone, p.threshold.toInt(), p.keyWeight.toInt(), p.requested.joinToString())
                     else p.notes.joinToString(" "), fontSize = 13.sp, color = Cor.secundario)
            }
        }
        SheetField(proposer, { proposer = it }, stringResource(R.string.msig_proposer))
        SheetField(openName, { openName = it }, stringResource(R.string.msig_proposal_name_optional))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(enabled = proposer.isNotBlank() && !loading, modifier = Modifier.weight(1f), onClick = {
                if (openName.isBlank()) scope.launch { load() } else opened = proposer.trim().lowercase() to openName.trim().lowercase()
            }) { Text(if (openName.isBlank()) stringResource(R.string.msig_list) else stringResource(R.string.msig_open)) }
            androidx.compose.material3.Button(enabled = model.canSign(account), modifier = Modifier.weight(1f), onClick = { creating = true }) {
                Text(stringResource(R.string.msig_new_proposal))
            }
        }
        Text(stringResource(R.string.msig_no_indexer_hint),
            fontSize = 12.sp, color = Cor.secundario)
        error?.let { ErrorBanner(it) }
        if (loading) CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
        else if (rows.isEmpty()) Text(stringResource(R.string.msig_none_open), color = Cor.secundario)
        rows.forEach { row ->
            GlassCard(Modifier.clickable { opened = row.proposer to row.proposalName }, padding = 14.dp) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(row.proposalName, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold, style = chainStyle())
                        Text(stringResource(R.string.msig_row_status, row.expiration, row.provided.toInt(), row.requested.toInt()), fontSize = 12.sp, color = Cor.secundario)
                    }
                    if (row.expired) Badge(stringResource(R.string.msig_badge_expired), Cor.perigo)
                }
            }
        }
    }
    if (creating) NewProposalSheet(model, activity) { creating = false; scope.launch { load() } }
}

@Composable
private fun MsigDetail(model: AppModel, activity: FragmentActivity, proposer: String, name: String, onBack: () -> Unit) {
    val account = model.account ?: return
    val network = model.network ?: return
    val scope = rememberCoroutineScope()
    var proposal by remember { mutableStateOf<MsigProposal?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var request by remember { mutableStateOf<MsigRequest?>(null) }
    var confirmCancel by remember { mutableStateOf(false) }

    suspend fun load() {
        error = null
        try {
            proposal = core { msigProposal(network.node, network.chainId, proposer, name) }
        } catch (e: Exception) {
            proposal = null
            error = message(activity, e)
        }
    }
    LaunchedEffect(proposer, name) { load() }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            QuietButton("‹ " + stringResource(R.string.msig_proposals), onClick = onBack)
        }
        Text("$proposer / $name", fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold, fontSize = 18.sp, style = chainStyle())
        error?.let { ErrorBanner(it) }
        val p = proposal
        if (p == null) {
            if (error == null) CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
            return@Column
        }
        Text("Hash ${p.proposalHash}", fontFamily = FontFamily.Monospace, fontSize = 11.sp, color = Cor.secundario, style = chainStyle())
        Warnings(p.warnings)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            when {
                p.expired -> Badge(stringResource(R.string.msig_badge_expired), Cor.perigo)
                p.executable -> Badge(stringResource(R.string.msig_badge_ready), Cor.sucesso)
                else -> Badge(stringResource(R.string.msig_badge_waiting), Cor.aviso)
            }
            if (p.delaySec > 0u) Badge(stringResource(R.string.msig_badge_delay, p.delaySec.toInt()), Cor.aviso)
        }
        Text(stringResource(R.string.msig_what_it_does).uppercase(), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = Cor.secundario)
        if (p.decoded) ActionList(p.inner)
        else Text(stringResource(R.string.msig_unreadable), color = Cor.perigo)
        Text(stringResource(R.string.msig_approvals).uppercase(), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = Cor.secundario)
        p.auth.forEach { Threshold(it) }
        GlassCard(padding = 14.dp) {
            val invalidated = stringResource(R.string.msig_invalidated_lower)
            val you = stringResource(R.string.msig_you_lower)
            p.provided.forEach { a ->
                Text("✓ ${a.level}" + if (a.level in p.invalidated) " ($invalidated)" else "", fontFamily = FontFamily.Monospace, fontSize = 13.sp, color = Cor.sucesso, style = chainStyle())
            }
            p.requested.forEach { a ->
                Text("○ ${a.level}" + if (a.level == account.authority) "  ← $you" else "", fontFamily = FontFamily.Monospace, fontSize = 13.sp, color = Cor.secundario, style = chainStyle())
            }
        }
        val canSign = model.canSign(account)
        val mine = account.authority
        if (!canSign) Text(stringResource(R.string.watch_only_cannot_sign), color = Cor.secundario)
        if (canSign && p.decoded && !p.expired && p.requested.any { it.level == mine })
            PrimaryButton(stringResource(R.string.msig_approve)) { request = MsigRequest(activity.getString(R.string.msig_approve_title), MsigOp.Approve(p.proposer, p.proposalName, p.proposalHash), p.proposalHash) }
        if (canSign && p.decoded && !p.expired)
            PrimaryButton(stringResource(R.string.msig_execute), enabled = true) { request = MsigRequest(activity.getString(R.string.msig_execute_title), MsigOp.Exec(p.proposer, p.proposalName, p.proposalHash), p.proposalHash) }
        if (canSign && p.provided.any { it.level == mine })
            QuietButton(stringResource(R.string.msig_unapprove)) { request = MsigRequest(activity.getString(R.string.msig_unapprove), MsigOp.Unapprove(p.proposer, p.proposalName), p.proposalHash) }
        if (canSign && (account.name == p.proposer || p.expired))
            QuietButton(stringResource(R.string.msig_cancel_proposal)) { confirmCancel = true }
    }

    if (confirmCancel) DangerSheet(stringResource(R.string.msig_cancel_proposal), stringResource(R.string.msig_cancel_detail), stringResource(R.string.msig_review_cancel),
        onDismiss = { confirmCancel = false }) {
        val p = proposal
        confirmCancel = false
        if (p != null) request = MsigRequest(activity.getString(R.string.msig_cancel_proposal), MsigOp.Cancel(p.proposer, p.proposalName), p.proposalHash)
    }
    request?.let { r -> MsigReviewSheet(model, activity, r) { request = null; scope.launch { load() } } }
}

@Composable
private fun Warnings(warnings: List<String>) {
    if (warnings.isEmpty()) return
    GlassCard(padding = 12.dp) {
        warnings.forEach { w ->
            Text("⚠ $w", fontSize = 13.sp, color = if ("Quem controla isso" in w || "Whoever controls this" in w) Cor.perigo else Cor.aviso, modifier = Modifier.padding(vertical = 2.dp))
        }
    }
}

@Composable
private fun Threshold(status: MsigAuthStatus) {
    GlassCard(padding = 14.dp) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(status.authority, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold, style = chainStyle(), modifier = Modifier.weight(1f))
            Badge(stringResource(R.string.msig_weight_progress, status.approvedWeight.toInt(), status.threshold.toInt()), if (status.satisfied) Cor.sucesso else Cor.aviso)
        }
        LinearProgressIndicator(progress = { (status.approvedWeight.toFloat() / maxOf(status.threshold, 1u).toFloat()).coerceAtMost(1f) },
            modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp), color = if (status.satisfied) Cor.sucesso else Cor.primaria)
        status.entries.forEach { e ->
            Row {
                Text(if (e.approved) "✓" else "○", color = if (e.approved) Cor.sucesso else Cor.secundario, modifier = Modifier.width(18.dp))
                Text(e.label, fontFamily = FontFamily.Monospace, fontSize = 12.sp, maxLines = 1, style = chainStyle(), modifier = Modifier.weight(1f))
                Text(stringResource(R.string.msig_weight, e.weight.toInt()) + if (e.note.isNotEmpty()) " · ${e.note}" else "", fontSize = 11.sp, color = Cor.secundario)
            }
        }
    }
}

/** Revisar → digital → assinar → transmitir, com a transação interna e o hash em destaque. */
@Composable
fun MsigReviewSheet(model: AppModel, activity: FragmentActivity, request: MsigRequest, onClose: () -> Unit) {
    val account = request.signer ?: model.account ?: return
    val network = model.network ?: return
    val scope = rememberCoroutineScope()
    var prepared by remember { mutableStateOf<MsigPrepared?>(null) }
    var signed by remember { mutableStateOf<SignedTx?>(null) }
    var doneId by remember { mutableStateOf<String?>(null) }
    var working by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(request) {
        try {
            prepared = core {
                request.op?.let { msigPrepare(network.node, network.chainId, account.name, account.permission, it) }
                    ?: request.propose!!(network.node, network.chainId, account.name, account.permission)
            }
        } catch (e: Exception) {
            error = message(activity, e)
        }
    }

    LastroSheet(request.title, { if (!working) onClose() }, badge = { Badge(network.name.uppercase(), if (network.isTestnet) Cor.testnet else Cor.secundario) }) {
        Text(stringResource(R.string.msig_signs, account.authority), fontSize = 13.sp, color = Cor.secundario)
        val tx = prepared
        val id = doneId
        // Conferido aqui, fora do núcleo: sha256 dos bytes internos mostrados = hash da proposta = o que a
        // pessoa abriu, e está dentro dos bytes assinados (no approve, o hash; no propose, os bytes).
        val computed = tx?.let { sha256Hex(it.inner.packedHex) }
        val outer = tx?.prepared?.packedHex?.lowercase().orEmpty()
        val bound = when (tx?.prepared?.actions?.firstOrNull()?.action) {
            "approve" -> computed != null && outer.contains(computed)
            "propose" -> outer.contains(tx.inner.packedHex.lowercase())
            else -> true
        }
        val hashOk = tx != null && computed == tx.proposalHash.lowercase() && bound &&
            (request.expectedHash?.lowercase()?.let { it == computed } ?: true)
        when {
            id != null -> {
                Text(stringResource(R.string.broadcasted), fontWeight = FontWeight.SemiBold, color = Cor.sucesso)
                Text(id, fontFamily = FontFamily.Monospace, fontSize = 11.sp, color = Cor.secundario, style = chainStyle())
                PrimaryButton(stringResource(R.string.done), onClick = onClose)
                return@LastroSheet
            }
            tx == null -> if (error == null) Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(Modifier.width(22.dp))
                Text(stringResource(R.string.msig_rereading), modifier = Modifier.padding(start = 10.dp))
            }
            else -> {
                if (signed != null) Text(stringResource(R.string.signed_not_broadcast), fontWeight = FontWeight.SemiBold)
                Warnings(tx.warnings)
                Text(stringResource(R.string.msig_inner_tx).uppercase(), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = Cor.secundario)
                if (tx.inner.actions.isEmpty()) Text(stringResource(R.string.msig_not_decoded), color = Cor.secundario) else ActionList(tx.inner)
                Text(if (hashOk) "✓ " + stringResource(R.string.msig_hash_ok, tx.proposalHash) else "✗ " + stringResource(R.string.msig_hash_mismatch),
                    fontFamily = FontFamily.Monospace, fontSize = 11.sp, color = if (hashOk) Cor.sucesso else Cor.perigo)
                Text(stringResource(R.string.msig_you_sign).uppercase(), fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = Cor.secundario)
                ActionList(tx.prepared)
            }
        }
        error?.let { ErrorBanner(it) }
        val signedTx = signed
        if (tx != null && signedTx == null) {
            PrimaryButton(stringResource(R.string.sign), enabled = !working && hashOk && model.canSign(account)) {
                scope.launch {
                    working = true
                    error = null
                    try {
                        val publicKey = account.publicKey ?: throw VaultException(activity.getString(R.string.error_watch_only))
                        val key = Vault.unwrap(activity, publicKey, activity.getString(R.string.msig_biometric_as, request.title, account.authority))
                        signed = try { core { signTransactionWithKey(tx.prepared, key, publicKey) } } finally { key.fill(0) }
                    } catch (e: Exception) {
                        error = message(activity, e)
                        model.vaultVersion++
                    }
                    working = false
                }
            }
        } else if (signedTx != null) {
            PrimaryButton(stringResource(R.string.broadcast), enabled = !working) {
                scope.launch {
                    working = true
                    error = null
                    try {
                        doneId = core { broadcastTransaction(network.node, signedTx) }
                    } catch (e: Exception) {
                        error = message(activity, e)
                    }
                    working = false
                }
            }
        }
        QuietButton(if (signed == null) stringResource(R.string.cancel) else stringResource(R.string.dont_broadcast), enabled = !working, onClick = onClose)
    }
}

/** `initial`: ações vindas da folha de envio ("propor em vez de enviar"). */
@Composable
fun NewProposalSheet(model: AppModel, activity: FragmentActivity, initial: List<ActionRequest> = emptyList(), onClose: () -> Unit) {
    val account = model.account ?: return
    val network = model.network ?: return
    val proposers = model.accounts.filter { it.networkId == account.networkId && model.canSign(it) }
    // O proponente padrão é outra conta com chave: a atual muitas vezes é a que não assina sozinha.
    var proposerId by remember { mutableStateOf((proposers.firstOrNull { it.id != account.id } ?: proposers.firstOrNull())?.id) }
    var targetActor by remember { mutableStateOf(account.name) }
    var targetPerm by remember { mutableStateOf("active") }
    var plan by remember { mutableStateOf<MsigPlan?>(null) }
    var planError by remember { mutableStateOf<String?>(null) }
    var kind by remember { mutableStateOf("token") }
    var to by remember { mutableStateOf("") }
    var amount by remember { mutableStateOf("") }
    var memo by remember { mutableStateOf("") }
    var ids by remember { mutableStateOf("") }
    var contract by remember { mutableStateOf("") }
    var action by remember { mutableStateOf("") }
    var data by remember { mutableStateOf("") }
    var name by remember { mutableStateOf(msigRandomProposalName()) }
    var days by remember { mutableStateOf("7") }
    var error by remember { mutableStateOf<String?>(null) }
    var review by remember { mutableStateOf<MsigRequest?>(null) }

    LaunchedEffect(targetActor, targetPerm) {
        plan = null
        planError = null
        if (!isValidAccountName(targetActor) || !isValidAccountName(targetPerm)) return@LaunchedEffect
        kotlinx.coroutines.delay(300)
        try {
            plan = core { msigPlan(network.node, targetActor, targetPerm) }
        } catch (e: Exception) {
            planError = message(activity, e)
        }
    }

    review?.let { r ->
        MsigReviewSheet(model, activity, r) { review = null; onClose() }
        return
    }

    LastroSheet(stringResource(R.string.msig_new_proposal), onClose, subtitle = stringResource(R.string.msig_new_subtitle_phone)) {
        SheetField(targetActor, { targetActor = it.trim().lowercase() }, stringResource(R.string.msig_acting_account))
        SheetField(targetPerm, { targetPerm = it.trim().lowercase() }, stringResource(R.string.permission))
        plan?.let { p ->
            SheetInfo(stringResource(R.string.msig_request_approval_from), p.requested.joinToString().ifEmpty { "—" }, stringResource(R.string.msig_threshold_lower, p.threshold.toInt()))
            p.notes.forEach { Text(it, fontSize = 12.sp, color = Cor.secundario) }
        }
        planError?.let { Text(it, fontSize = 12.sp, color = Cor.perigo) }
        Text(stringResource(R.string.msig_who_proposes), fontSize = 12.sp, color = Cor.secundario)
        if (proposers.isEmpty()) Text(stringResource(R.string.msig_no_proposer), fontSize = 12.sp, color = Cor.perigo)
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.horizontalScroll(rememberScrollState())) {
            proposers.forEach { a -> FilterChip(proposerId == a.id, { proposerId = a.id }, { Text(a.authority, style = chainStyle()) }) }
        }
        if (initial.isNotEmpty()) Text(pluralStringResource(R.plurals.msig_initial_actions, initial.size, initial.size), color = Cor.secundario)
        else Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            listOf("token" to stringResource(R.string.msig_kind_token), "nft" to "NFT", "burn" to stringResource(R.string.burn), "raw" to stringResource(R.string.msig_kind_raw_short)).forEach { (k, label) ->
                FilterChip(kind == k, { kind = k }, { Text(label) })
            }
        }
        if (initial.isEmpty()) when (kind) {
            "token" -> {
                SheetField(to, { to = it.trim().lowercase() }, stringResource(R.string.msig_to))
                SheetField(amount, { amount = it }, stringResource(R.string.msig_amount_symbol, network.symbol), KeyboardType.Decimal)
                SheetField(memo, { memo = it }, stringResource(R.string.msig_memo))
            }
            "nft" -> {
                SheetField(to, { to = it.trim().lowercase() }, stringResource(R.string.msig_to))
                SheetField(ids, { ids = it }, stringResource(R.string.msig_nft_ids_phone))
                SheetField(memo, { memo = it }, stringResource(R.string.msig_memo))
            }
            "burn" -> SheetField(ids, { ids = it }, stringResource(R.string.msig_nft_id), KeyboardType.Number)
            else -> {
                SheetField(contract, { contract = it.trim().lowercase() }, stringResource(R.string.msig_contract))
                SheetField(action, { action = it.trim().lowercase() }, stringResource(R.string.msig_action))
                SheetField(data, { data = it.trim() }, stringResource(R.string.msig_data_hex))
            }
        }
        SheetField(name, { name = it.trim().lowercase() }, stringResource(R.string.msig_proposal_name))
        SheetField(days, { days = it.filter(Char::isDigit) }, stringResource(R.string.msig_validity_days), KeyboardType.Number)
        error?.let { ErrorBanner(it) }
        val proposer = proposers.firstOrNull { it.id == proposerId }
        PrimaryButton(stringResource(R.string.review), enabled = plan?.canPropose == true && proposer != null) {
            val inner: MsigInnerAction? = if (initial.isNotEmpty()) MsigInnerAction.Typed(initial[0]) else when (kind) {
                "token" -> formatQuantity(amount, network.precision, network.symbol)?.let {
                    MsigInnerAction.Typed(ActionRequest.TokenTransfer(network.tokenContract, targetActor, to, it, memo)) }
                "nft" -> ids.split(",").mapNotNull { it.trim().toULongOrNull() }.takeIf { it.isNotEmpty() }?.let {
                    MsigInnerAction.Typed(ActionRequest.NftTransfer(targetActor, to, it, memo)) }
                "burn" -> ids.trim().toULongOrNull()?.let { MsigInnerAction.Typed(ActionRequest.NftBurn(targetActor, it)) }
                else -> MsigInnerAction.Raw(contract, action, data)
            }
            val d = days.toIntOrNull()
            if (inner == null || d == null || d !in 1..30) {
                error = activity.getString(R.string.msig_fill_action_days)
                return@PrimaryButton
            }
            error = null
            val (actor, perm, proposal, seconds) = listOf(targetActor, targetPerm, name, (d * 86_400).toString())
            val actions = if (initial.isNotEmpty()) initial.map { MsigInnerAction.Typed(it) } else listOf(inner)
            review = MsigRequest(activity.getString(R.string.msig_propose), signer = proposer, propose = { node, chain, who, whoPerm ->
                msigPreparePropose(node, chain, who, whoPerm, actor, perm, actions, proposal, seconds.toUInt())
            })
        }
        QuietButton(stringResource(R.string.cancel), onClick = onClose)
    }
}
