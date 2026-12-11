package app.lastro.wallet

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.launch

class MainActivity : FragmentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // No app de verdade, a tela não aparece em capturas nem na lista de apps recentes.
        if (!BuildConfig.DEBUG) {
            window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        }
        val model = AppModel(applicationContext)
        // Só no app de testes: abrir já com uma conta somente leitura, para conferir rede e telas.
        if (BuildConfig.DEBUG) {
            intent?.getStringExtra("dev_watch")?.let { name ->
                model.add(Account(name = name, permission = "active", publicKey = null, networkId = "wax-testnet"))
            }
        }
        // Só no app de testes: prova o cofre com uma chave descartável (pede a digital uma vez).
        if (BuildConfig.DEBUG && intent?.getBooleanExtra("dev_vault", false) == true) {
            lifecycleScope.launch {
                val tag = "LastroDevVault"
                try {
                    val key = core { uniffi.lastro_core.keyGenerate() }
                    val publicKey = key.publicKey
                    val original = key.privateKey.copyOf()
                    Vault.store(applicationContext, key)
                    val back = Vault.unwrap(this@MainActivity, publicKey, "Teste do cofre (chave descartável)")
                    val same = back.contentEquals(original)
                    val net = model.networks.first { it.id == "wax-testnet" }
                    val tx = core {
                        uniffi.lastro_core.prepareTransaction(net.node, net.chainId, "looterywish1", "active",
                            listOf(uniffi.lastro_core.ActionRequest.TokenTransfer(net.tokenContract, "looterywish1", "eosio.null", "0.00000001 WAX", "teste")), 120u)
                    }
                    val signed = core { uniffi.lastro_core.signTransactionWithKey(tx, back, publicKey) }
                    back.fill(0); original.fill(0)
                    android.util.Log.i(tag, "RESULT same=$same signatures=${signed.signatures.size} sigPrefix=${signed.signatures.first().take(7)}")
                    Vault.delete(applicationContext, publicKey)
                    android.util.Log.i(tag, "RESULT deleted remaining=${Vault.count(applicationContext)}")
                } catch (e: Exception) {
                    android.util.Log.i(tag, "RESULT error=${message(applicationContext, e)}")
                }
            }
        }
        // Só no app de testes: cria uma conta com chave descartável, para abrir links de teste.
        if (BuildConfig.DEBUG && intent?.getStringExtra("dev_key") != null) {
            val name = intent.getStringExtra("dev_key")!!
            if (model.accounts.none { it.name == name }) {
                val key = uniffi.lastro_core.keyGenerate()
                val publicKey = key.publicKey
                Vault.store(applicationContext, key)
                model.add(Account(name = name, permission = "active", publicKey = publicKey, networkId = "wax-testnet"))
            }
        }
        // Os avisos de segurança do núcleo saem no idioma da interface.
        uniffi.lastro_core.setLanguage(resources.configuration.locales[0].toLanguageTag())
        IncomingLinks.receive(intent)
        val startTab = if (BuildConfig.DEBUG) intent?.getStringExtra("dev_tab") else null
        setContent {
            LastroTheme { LastroApp(model, this, startTab) }
        }
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        IncomingLinks.receive(intent)
    }
}
