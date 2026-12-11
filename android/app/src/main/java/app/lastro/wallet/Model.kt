package app.lastro.wallet

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import uniffi.lastro_core.AccountInfo
import uniffi.lastro_core.accountInfo
import uniffi.lastro_core.tokenBalances
import java.io.File
import java.util.UUID

data class Network(
    val id: String = UUID.randomUUID().toString(),
    val name: String,
    val chainId: String,
    val node: String,
    val atomicApi: String,
    val imageTemplate: String = ATOMIC_RESIZER,
    val tokenContract: String = "eosio.token",
    val symbol: String,
    val precision: Int,
    val isTestnet: Boolean = false,
) {
    companion object {
        const val ATOMIC_RESIZER = "https://resizer.atomichub.io/images/v1/preview?ipfs={hash}&size=370"

        // Ids fixos: as redes padrão são as mesmas em qualquer instalação.
        val defaults = listOf(
            Network("wax", "WAX", "1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4",
                "https://wax.greymass.com", "https://wax.api.atomicassets.io", symbol = "WAX", precision = 8),
            Network("wax-testnet", "WAX Testnet", "f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12",
                "https://waxtestnet.greymass.com", "https://test.wax.api.atomicassets.io", symbol = "WAX", precision = 8, isTestnet = true),
            Network("eos", "EOS", "aca376f206b8fc25a6ed44dbdc66547c36c6c33e3a119ffbeaef943642f0e906",
                "https://eos.greymass.com", "https://eos.api.atomicassets.io", symbol = "EOS", precision = 4),
            Network("telos", "Telos", "4667b205c6838ef70ff7988f6e8257e8be0e1284a2f59699054a018f743b1d11",
                "https://telos.greymass.com", "https://telos.api.atomicassets.io", symbol = "TLOS", precision = 4),
        )
    }
}

data class Account(
    val id: String = UUID.randomUUID().toString(),
    val name: String,
    val permission: String,
    /** Chave pública cuja chave privada está no cofre. `null` = somente leitura. */
    val publicKey: String?,
    val networkId: String,
) {
    val authority get() = "$name@$permission"
}

/** Chamadas ao núcleo Rust são bloqueantes; rodam fora da thread principal. */
suspend fun <T> core(block: () -> T): T = withContext(Dispatchers.IO) { block() }

/** Texto do erro para a pessoa. Mensagens do núcleo Rust ainda vêm em português (ver relatório de i18n). */
fun message(context: Context, error: Throwable): String =
    error.message?.takeIf { it.isNotBlank() } ?: context.getString(R.string.error_unexpected)

class AppModel(private val context: Context) {
    var networks by mutableStateOf(Network.defaults)
        private set
    var accounts by mutableStateOf(listOf<Account>())
        private set
    var selectedId by mutableStateOf<String?>(null)
        private set

    var info by mutableStateOf<AccountInfo?>(null)
    var balances by mutableStateOf(listOf<String>())
    var loading by mutableStateOf(false)
    var loadError by mutableStateOf<String?>(null)
    /** Muda a cada alteração no cofre, para a interface reavaliar quem tem chave. */
    var vaultVersion by mutableStateOf(0)

    val account: Account? get() = accounts.firstOrNull { it.id == selectedId } ?: accounts.firstOrNull()
    val network: Network? get() = account?.let { networkOf(it) } ?: networks.firstOrNull()

    fun networkOf(account: Account) = networks.firstOrNull { it.id == account.networkId }

    fun canSign(account: Account?): Boolean {
        vaultVersion // leitura para recompor quando o cofre muda
        return account != null && Vault.has(context, account.publicKey)
    }

    init {
        load()
    }

    fun select(id: String) {
        selectedId = id
        info = null
        balances = emptyList()
        save()
    }

    fun add(account: Account) {
        val existing = accounts.firstOrNull {
            it.name == account.name && it.permission == account.permission && it.networkId == account.networkId
        }
        if (existing != null) {
            // Reimportar pode trazer a chave de uma conta que estava como somente leitura.
            if (existing.publicKey == null && account.publicKey != null) {
                accounts = accounts.map { if (it.id == existing.id) it.copy(publicKey = account.publicKey) else it }
            }
            selectedId = existing.id
        } else {
            accounts = accounts + account
            selectedId = account.id
        }
        vaultVersion++
        save()
    }

    fun addAll(newAccounts: List<Account>) {
        newAccounts.forEach { add(it) }
    }

    /** Tira a conta da lista. A chave continua no cofre: apagar chave é outra ação. */
    fun remove(account: Account) {
        accounts = accounts.filterNot { it.id == account.id }
        if (selectedId == account.id) selectedId = accounts.firstOrNull()?.id
        save()
    }

    fun addNetwork(network: Network): Network {
        networks.firstOrNull { it.chainId.equals(network.chainId, ignoreCase = true) }?.let { return it }
        networks = networks + network
        save()
        return network
    }

    fun deleteAllKeys() {
        Vault.reset(context)
        vaultVersion++
    }

    suspend fun refresh() {
        val account = account
        val network = network
        if (account == null || network == null) {
            info = null
            balances = emptyList()
            return
        }
        loading = true
        loadError = null
        try {
            val (newInfo, newBalances) = coroutineScope {
                val i = async { core { accountInfo(network.node, account.name) } }
                val b = async { core { tokenBalances(network.node, network.tokenContract, account.name) } }
                i.await() to b.await()
            }
            if (this.account?.id == account.id) {
                info = newInfo
                balances = newBalances
            }
        } catch (e: Exception) {
            if (this.account?.id == account.id) {
                info = null
                balances = emptyList()
                loadError = message(context, e)
            }
        } finally {
            loading = false
        }
    }

    // ---- persistência: só redes e nomes de conta, nenhum segredo ----

    private val stateFile get() = File(context.filesDir, "state.json")

    private fun load() {
        val root = runCatching { JSONObject(stateFile.readText()) }.getOrNull() ?: return
        val nets = root.optJSONArray("networks")?.let { array ->
            (0 until array.length()).map { array.getJSONObject(it) }.map {
                Network(it.getString("id"), it.getString("name"), it.getString("chainId"), it.getString("node"),
                    it.getString("atomicApi"), it.getString("imageTemplate"), it.getString("tokenContract"),
                    it.getString("symbol"), it.getInt("precision"), it.getBoolean("isTestnet"))
            }
        }.orEmpty()
        if (nets.isNotEmpty()) networks = nets
        accounts = root.optJSONArray("accounts")?.let { array ->
            (0 until array.length()).map { array.getJSONObject(it) }.map {
                Account(it.getString("id"), it.getString("name"), it.getString("permission"),
                    it.optString("publicKey").takeIf { key -> key.isNotEmpty() }, it.getString("networkId"))
            }
        }.orEmpty()
        selectedId = root.optString("selectedId").takeIf { it.isNotEmpty() } ?: accounts.firstOrNull()?.id
    }

    private fun save() {
        val root = JSONObject()
        root.put("networks", JSONArray(networks.map {
            JSONObject().put("id", it.id).put("name", it.name).put("chainId", it.chainId).put("node", it.node)
                .put("atomicApi", it.atomicApi).put("imageTemplate", it.imageTemplate)
                .put("tokenContract", it.tokenContract).put("symbol", it.symbol)
                .put("precision", it.precision).put("isTestnet", it.isTestnet)
        }))
        root.put("accounts", JSONArray(accounts.map {
            JSONObject().put("id", it.id).put("name", it.name).put("permission", it.permission)
                .put("publicKey", it.publicKey ?: "").put("networkId", it.networkId)
        }))
        root.put("selectedId", selectedId ?: "")
        val tmp = File(context.filesDir, "state.json.tmp")
        tmp.writeText(root.toString())
        tmp.renameTo(stateFile)
    }
}

/**
 * Converte o que a pessoa digitou ("1,5") na quantia exata que a rede espera ("1.50000000 WAX").
 * Só texto e inteiros: nenhum arredondamento de ponto flutuante.
 */
fun formatQuantity(input: String, precision: Int, symbol: String): String? {
    val cleaned = input.trim().replace(',', '.')
    val parts = cleaned.split('.')
    if (parts.size > 2) return null
    val whole = parts[0]
    val fraction = parts.getOrElse(1) { "" }
    val digits = { s: String -> s.all { it in '0'..'9' } }
    if (whole.isEmpty() || !digits(whole) || !digits(fraction) || fraction.length > precision) return null
    val padded = fraction + "0".repeat(precision - fraction.length)
    if ((whole + padded).all { it == '0' }) return null
    return if (precision == 0) "$whole $symbol" else "$whole.$padded $symbol"
}
