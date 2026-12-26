package dev.kkaepkit

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import org.json.JSONObject
import java.io.*
import java.net.*
import java.security.*
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import javax.net.ssl.*

private const val ALIAS = "KkaepKit-device-v1-ec"
private fun hash(vararg parts: ByteArray): ByteArray =
    MessageDigest.getInstance("SHA-256").apply { parts.forEach { update(it) } }.digest()

private fun ByteArray.hex() = joinToString("") { "%02x".format(it) }
private fun String.bytes(): ByteArray {
    require(length == 64 && matches(Regex("[0-9a-f]+")))
    return ByteArray(32) { substring(2*it,2*it+2).toInt(16).toByte() }
}

private class Identity : X509ExtendedKeyManager() {
    private val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    init {
        if (!store.containsAlias(ALIAS)) {
            val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                // Android 10 Conscrypt passes the precomputed TLS digest to the EC signer.
                .setDigests(KeyProperties.DIGEST_NONE, KeyProperties.DIGEST_SHA256)
                .build()
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC,"AndroidKeyStore")
                .apply { initialize(spec) }.generateKeyPair()
        }
    }
    override fun getCertificateChain(alias: String) = arrayOf(store.getCertificate(alias) as X509Certificate)
    override fun getPrivateKey(alias: String) = store.getKey(alias,null) as PrivateKey
    override fun getClientAliases(type: String?, issuers: Array<out Principal>?) = if(type=="EC") arrayOf(ALIAS) else null
    override fun chooseClientAlias(types: Array<out String>?, issuers: Array<out Principal>?, socket: Socket?) =
        if(types?.contains("EC")==true) ALIAS else null
    override fun getServerAliases(type: String?, issuers: Array<out Principal>?): Array<String>? = null
    override fun chooseServerAlias(type: String?, issuers: Array<out Principal>?, socket: Socket?): String? = null
}

private class Peer(val pin: String?) : X509TrustManager {
    override fun checkClientTrusted(chain: Array<X509Certificate>, auth: String) { throw CertificateException() }
    override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
    override fun checkServerTrusted(chain: Array<X509Certificate>, auth: String) {
        val cert = chain.singleOrNull() ?: throw CertificateException()
        cert.checkValidity()
        cert.verify(cert.publicKey)
        if (pin != null && pin != hash(cert.encoded).hex()) throw CertificateException("pin")
        // With no stored pin, this socket may only complete the numeric registration.
    }
}

internal class Channel(socket: SSLSocket) {
    private val input = DataInputStream(socket.inputStream)
    private val output = DataOutputStream(socket.outputStream)
    fun send(op: String, vararg values: Pair<String,Any>) {
        val obj = JSONObject().put("op",op)
        for ((k,v) in values) obj.put(k,v)
        val bytes = obj.toString().toByteArray()
        require(bytes.size <= 1048576)
        output.writeInt(bytes.size)
        output.writeShort(256)
        output.write(bytes)
        output.flush()
    }
    fun pad(session:String,seq:Long,time:Long,kind:Int,x:Int,y:Int){
        val frame=java.nio.ByteBuffer.allocate(91)
        frame.putInt(85).putShort(257).put(session.toByteArray(Charsets.US_ASCII))
            .putLong(seq).putLong(time).put(kind.toByte()).putShort(x.toShort()).putShort(y.toShort())
        output.write(frame.array())
        output.flush()
    }
    fun read(): JSONObject {
        val n = input.readInt()
        require(n in 2..1048576 && input.readUnsignedShort() == 256)
        val bytes = ByteArray(n)
        input.readFully(bytes)
        val obj = JSONObject(String(bytes,Charsets.UTF_8))
        when(obj.getString("op")) {
            "version" -> error("PC와 휴대폰의 앱 버전을 확인해 주세요.")
            "reset" -> error("PC에서 기존 등록을 해제하고 다시 등록해 주세요.")
            "denied" -> error("PC에서 연결을 허용하지 않았어요.")
        }
        return obj
    }
}

data class Screen(val stage: String, val code: String = "", val mask: Int = 0, val message: String = "", val video: String = "", val epoch:Long = 0, val overlay:Boolean=false, val pieces:Map<String,String> = emptyMap(),
    val buttons:List<Shortcut> = emptyList(), val revision:Long=0, val feedback:String="",
    val reconnect:Boolean=true,val retryable:Boolean=false,val videoCycle:Long=0,
    val pad:Boolean=false,val task:BuildTask?=null,val ratio:Int=42, val splitError:Boolean=false)

internal fun validPcAddress(address:String):Boolean {
    val parts=address.split('.')
    return parts.size==4 && parts.all { it.toIntOrNull() in 0..255 && it.toIntOrNull().toString()==it }
}

class Link(private val context: Context, private val show: (Screen)->Unit) {
    @Volatile private var transport: Socket? = null
    @Volatile private var cancelled = false
    @Volatile var confirmed = false
    @Volatile private var endpoint: Endpoint? = null
    // Refresh the offset on control round trips to bound clock drift during long streams.
    @Volatile internal var clockOffset:Long?=null
    @Volatile internal var report: Pair<Long,LongArray>? = null
    internal fun endpoint(epoch:Long) = endpoint?.takeIf { it.epoch==epoch && !cancelled }
    private sealed interface Request
    private data class Tap(val revision:Long,val index:Int,val time:Long=System.nanoTime()/1000):Request
    private data class BuildRequest(val task:BuildTask,val time:Long=System.nanoTime()/1000):Request
    internal fun build(task:BuildTask)=!cancelled && taps.offer(BuildRequest(task))
    private data class Split(val epoch:Long,val previous:Int,val percent:Int):Request
    private val taps=java.util.concurrent.LinkedBlockingDeque<Request>(16)
    private class Pad(val generation:Long,val kind:Int,val x:Int,val y:Int,val time:Long):Request
    @Volatile private var padGeneration=0L
    fun clearPad(){
        padGeneration++
        taps.removeIf { it is Pad }
    }
    internal fun pointer(kind:Int,x:Int=0,y:Int=0,time:Long=System.nanoTime()/1000):Boolean{
        if(cancelled)return false
        val generation=padGeneration
        val tail=taps.peekLast() as? Pad
        if(kind<2 && tail!=null && tail.kind==kind && time-tail.time<80000 &&
            tail.generation==generation && kotlin.math.abs(tail.x+x)<=8192 && kotlin.math.abs(tail.y+y)<=8192 &&
            taps.removeLastOccurrence(tail)){
            if(tail.x+x==0 && tail.y+y==0)return true
            return taps.offer(Pad(generation,kind,tail.x+x,tail.y+y,tail.time))
        }
        return taps.offer(Pad(generation,kind,x,y,time))
    }
    fun resize(epoch:Long,previous:Int,percent:Int)=
        !cancelled && percent in 25..75 && taps.offer(Split(epoch,previous,percent))
    fun tap(revision:Long,index:Int):Boolean = !cancelled && taps.offer(Tap(revision,index))
    fun clearTaps(){ clearPad(); taps.clear() }
    fun stop() {
        clearTaps()
        endpoint=null
        cancelled = true
        runCatching { transport?.close() }
    }
    private val file = AtomicFile(File(context.noBackupFilesDir,"computers.json"))
    private fun load(): JSONObject {
        if (!file.baseFile.exists()) return JSONObject().put("schema",1)
        return JSONObject(String(file.readFully(),Charsets.UTF_8)).also { check(it.getInt("schema")==1) }
    }
    private fun save(pins: JSONObject) {
        val out = file.startWrite()
        try {
            out.write(pins.toString().toByteArray())
            file.finishWrite(out)
        } catch (e: Exception) { file.failWrite(out); throw e }
    }
    internal fun savedAddresses():List<String> {
        val pins=load()
        return pins.keys().asSequence().filter { address ->
            validPcAddress(address) &&
                pins.optString(address).matches(Regex("[0-9a-f]{64}"))
        }.sorted().toList()
    }

    fun forget(address: String) {
        val pins = load()
        pins.remove(address)
        save(pins)
    }
    fun connect(address: String, savedOnly:Boolean=false, recovering:Boolean=false) {
        var online = false
        var pending=false
        var building=false
        try {
            val ip = InetAddress.getByAddress(address.split('.').map { it.toInt().toByte() }.toByteArray())
            require(ip is Inet4Address && ip.isSiteLocalAddress)
            val cm = context.getSystemService(ConnectivityManager::class.java)
            val network = cm.activeNetwork ?: throw NoRouteToHostException()
            if(cm.getNetworkCapabilities(network)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)!=true)
                throw NoRouteToHostException()
            val pins = load()
            val pin = if(pins.has(address)) pins.getString(address) else null
            check(!savedOnly || pin!=null) { "저장한 PC 등록을 확인해 주세요." }
            val identity = Identity()
            val tls = SSLContext.getInstance("TLSv1.3")
            tls.init(arrayOf(identity), arrayOf(Peer(pin)), SecureRandom())
            network.socketFactory.createSocket().use { raw ->
                transport = raw
                check(!cancelled)
                raw.connect(InetSocketAddress(ip,8421),if(recovering)2800 else 5000)
                raw.soTimeout = 3000
                raw.tcpNoDelay = true
                (tls.socketFactory.createSocket(raw,address,8421,true) as SSLSocket).use { ssl ->
                    ssl.enabledProtocols = arrayOf("TLSv1.3")
                    ssl.soTimeout = 3000
                    ssl.startHandshake()
                    check(ssl.session.protocol=="TLSv1.3")
                    val pc = hash(ssl.session.peerCertificates.first().encoded)
                    val phone = hash(identity.getCertificateChain(ALIAS).first().encoded)
                    val np = ByteArray(32).also { SecureRandom().nextBytes(it) }
                    val channel = Channel(ssl)
                    val known = pin == pc.hex() || pins.keys().asSequence().any { pins.optString(it)==pc.hex() }
                    channel.send("hello","v" to 1,"channel" to "control","registered" to known,"recover" to recovering,
                        "name" to Build.MODEL,"commit" to hash("KK1-commit".toByteArray(),pc,phone,np).hex())
                    var response = channel.read()
                    if (response.getString("op")=="challenge") {
                        check(!recovering) { "PC 등록이 해제됐어요. 다시 등록해 주세요." }
                        val nh = response.getString("nonce").bytes()
                        channel.send("reveal","nonce" to np.hex())
                        check(channel.read().getString("op")=="compare")
                        val digest = hash("KK1-code".toByteArray(),pc,phone,np,nh)
                        val code = ((java.nio.ByteBuffer.wrap(digest).int.toLong() and 0xffffffffL)%1000000)
                            .toString().padStart(6,'0')
                        show(Screen("compare",code))
                        var sent = false
                        while (!cancelled) {
                            if (confirmed && !sent) { channel.send("confirm"); sent=true } else channel.send("poll")
                            val result = channel.read().getString("op")
                            if (result=="accept") {
                                check(sent && !cancelled)
                                channel.send("ack")
                                break
                            }
                            check(result=="waiting")
                            Thread.sleep(250)
                        }
                        check(!cancelled)
                        response=channel.read()
                    } else check(known)
                    val session=response.getString("session")
                    var videoCycle=0L
                    var seq=0L
                    var lastTap=0L
                    var feedback=""
                    var until=0L
                    val probes=java.util.ArrayDeque<Pair<Long,Long>>()
                    while (!cancelled) {
                        check(response.getString("op")=="snapshot" && response.getInt("v")==1 &&
                            response.getString("session")==session)
                        val mask = response.getInt("mask")
                        require(mask in 0..3)
                        if (!online && pin==null) save(pins.put(address,pc.hex()))
                        online=true
                        val video=response.optJSONObject("video")
                        val state=if(response.optBoolean("locked")) "locked" else if(mask and 1==0) "denied" else video?.optString("status") ?: "empty"
                        val epoch=video?.optLong("epoch") ?: 0L
                        // A pause and resume may arrive before Compose draws the paused state.
                        if(state=="ready" && endpoint?.epoch!=epoch)videoCycle++
                        if(state!="ready" || endpoint?.epoch!=epoch)report=null
                        endpoint=if(state=="ready") Endpoint(network,ip,address,session,epoch,pc.hex()) else null
                        val states=mutableMapOf<String,String>()
                        video?.optJSONArray("pieces")?.let { pieces ->
                            require(pieces.length()<=4)
                            repeat(pieces.length()) { i ->
                                val piece=pieces.getJSONObject(i)
                                states[piece.getString("id")]=piece.getString("state")
                            }
                        }
                        val ratio=response.optInt("ratio",42)
                        require(ratio in 25..75)
                        val splitError=response.optJSONObject("result")?.optBoolean("applied",true)==false
                        val deck=response.optJSONObject("deck")
                        val buttons=deck?.let { shortcuts(it.getJSONArray("items")) }.orEmpty()
                        val revision=deck?.getLong("revision") ?: 0L
                        if(pending){
                            val result=response.getJSONObject("result")
                            check(result.getLong("seq")==seq)
                            pending=false
                            feedback=result.getString("message")
                            until=System.nanoTime()+1_800_000_000L
                            if((context.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE)!=0){
                                val delay=clockOffset?.let { result.getLong("clock")+it-lastTap }
                                android.util.Log.d("KkaepKitTap","status="+result.getString("status")+" us="+delay+" rtt="+(System.nanoTime()/1000-lastTap))
                            }
                        }
                        val task=response.optJSONObject("task")?.let{
                            BuildTask(it.getLong("revision"),it.getString("state"),it.getString("name"),it.getBoolean("ready"),
                                it.getLong("ms"),it.getLong("typical"),if(it.isNull("code"))"" else it.getLong("code").toString())
                        }
                        building=task?.state=="run"
                        val pad=response.optBoolean("pad")
                        val received=System.nanoTime()/1000
                        val offset=clockOffset ?: (received-response.optLong("clock"))
                        if(state=="locked")clearTaps()
                        else if(mask and 2==0){
                            clearPad()
                            taps.removeIf { it is Tap || it is BuildRequest }
                        } else if(revision==0L)clearPad()
                        show(Screen("online",videoCycle=videoCycle,reconnect=response.optBoolean("reconnect",false),pad=pad,task=task,mask=mask,video=state,epoch=epoch,
                            buttons=buttons,revision=revision,ratio=ratio,splitError=splitError,feedback=if(System.nanoTime()<until)feedback else "",
                            overlay=video?.optBoolean("overlay")==true,pieces=states))
                        val request=taps.poll(150L,java.util.concurrent.TimeUnit.MILLISECONDS)
                        if(cancelled)break
                        if(state!="locked" && request is Pad && request.generation==padGeneration && pad && revision!=0L && mask and 2!=0){
                            if(System.nanoTime()/1000-request.time<250000){
                                lastTap=request.time
                                pending=true
                                channel.pad(session,++seq,lastTap-offset,request.kind,request.x,request.y)
                                response=channel.read()
                                continue
                            }
                            feedback="오래된 입력을 취소했어요."
                            until=System.nanoTime()+1_800_000_000L
                        }
                        if(request is BuildRequest && mask and 2!=0 && state!="locked" && System.nanoTime()/1000-request.time<1000000){
                            lastTap=request.time
                            pending=true
                            channel.send(if(request.task.state=="run")"task.stop" else "task.run",
                                "session" to session,"seq" to ++seq,"revision" to request.task.version)
                            response=channel.read()
                            continue
                        }
                        if(request is Split && mask and 1!=0 && state!="locked"){
                            channel.send("ratio","session" to session,"epoch" to request.epoch,
                                "previous" to request.previous,"ratio" to request.percent)
                            response=channel.read()
                            continue
                        }
                        val tap=if(mask and 2!=0 && state!="locked")request as? Tap else null
                        if(tap!=null && (tap.revision!=revision || System.nanoTime()/1000-tap.time>=250000)){
                            feedback="오래된 입력을 취소했어요."
                            until=System.nanoTime()+1_800_000_000L
                        } else if(tap!=null){
                            lastTap=tap.time
                            pending=true
                            channel.send("command","session" to session,"seq" to ++seq,
                                "revision" to tap.revision,"index" to tap.index)
                            response=channel.read()
                            continue
                        }
                        val stats=report?.takeIf { it.first==epoch && state=="ready" }
                        val sent=System.nanoTime()/1000
                        channel.send("ping","session" to session,"epoch" to epoch,
                            "report" to org.json.JSONArray(stats?.second?.toList() ?: emptyList<Long>()))
                        response=channel.read()
                        val end=System.nanoTime()/1000
                        val pcTime=response.optLong("clock")
                        if(pcTime>0 && end-sent in 1..100_000L){
                            probes.addLast((end-sent) to ((sent+end)/2-pcTime))
                            if(probes.size>20)probes.removeFirst()
                            if(probes.size>=5)clockOffset=probes.minByOrNull { it.first }?.second
                        }
                    }
                }
            }
        } catch (e: Exception) {
            if (!cancelled) {
                val certificate=generateSequence<Throwable>(e) { it.cause }.any { it is CertificateException }
                val retryable=e is IOException && !certificate && (online || e !is SSLException)
                val msg=when {
                    certificate -> "PC 인증서가 달라요. 등록 정보를 확인해 주세요."
                    e is NoRouteToHostException -> "Wi-Fi에 연결되어 있지 않아요."
                    pending -> "결과 확인 안 됨 · 연결이 끊겼어요."
                    building -> "빌드 상태 확인 안 됨"
                    online -> "연결이 끊겼어요. 등록 상태와 PC를 확인해 주세요."
                    e is IllegalStateException && e.message?.endsWith("요.")==true -> e.message!!
                    e is SSLException -> "인증 실패. PC에서 휴대폰 추가를 열어 주세요."
                    else -> "연결할 수 없어요. PC 주소, 네트워크와 방화벽을 확인해 주세요."
                }
                show(Screen("error",message=msg,retryable=retryable))
            }
        } finally { cancelled=true; clearTaps(); endpoint=null; transport=null }
    }
}

internal class Endpoint(val network:android.net.Network,val ip:InetAddress,val address:String,
    val session:String,val epoch:Long,private val pin:String) {
    fun open(raw:Socket):SSLSocket {
        raw.connect(InetSocketAddress(ip,8421),3000)
        raw.tcpNoDelay=true
        raw.soTimeout=3000
        val tls=SSLContext.getInstance("TLSv1.3")
        tls.init(arrayOf(Identity()),arrayOf(Peer(pin)),SecureRandom())
        val socket=tls.socketFactory.createSocket(raw,address,8421,true) as SSLSocket
        socket.enabledProtocols=arrayOf("TLSv1.3")
        socket.soTimeout=3000
        socket.startHandshake()
        return socket
    }
}
