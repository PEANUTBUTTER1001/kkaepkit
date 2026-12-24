package dev.kkaepkit.r0

import android.app.Activity
import android.media.MediaCodec
import android.media.MediaCodecList
import android.media.MediaFormat
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.*
import android.util.Log
import android.view.SurfaceView
import android.widget.*
import java.io.*
import java.net.*
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

private const val AVC = "video/avc"
private fun micros() = System.nanoTime() / 1000

class ProbeActivity : Activity() {
    private lateinit var video: SurfaceView
    private lateinit var status: TextView
    @Volatile private var listener: ServerSocket? = null
    @Volatile private var client: Socket? = null
    @Volatile private var stopped = true
    private var worker: Thread? = null
    private val folder by lazy { requireNotNull(getExternalFilesDir(null)) }
    private val decoder by lazy {
        MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.first {
            !it.isEncoder && it.isHardwareAccelerated && AVC in it.supportedTypes &&
                it.getCapabilitiesForType(AVC).videoCapabilities.areSizeAndRateSupported(1280,720,30.0)
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        video = SurfaceView(this)
        video.holder.setFixedSize(1280,720)
        status = TextView(this).apply { text = "R0-A · 1280 × 720 · 30 FPS" }
        val host = EditText(this).apply { hint = "허용할 PC의 Wi-Fi/LAN IPv4 주소" }
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(video, -1, resources.displayMetrics.widthPixels * 9 / 16)
            addView(status)
            addView(Button(context).apply {
                text = "시험 파일 재생"
                setOnClickListener { start(null) }
            })
            addView(host)
            addView(Button(context).apply {
                text = "Wi-Fi 시험 수신 시작 (평문 · 60초 대기)"
                setOnClickListener { start(host.text.toString().trim()) }
            })
        })
    }

    override fun onStop() {
        stopped = true
        listener?.close()
        client?.close()
        super.onStop()
    }

    private fun report(message: String) {
        Log.i("KkaepKitR0", message)
        runOnUiThread { status.text = message }
    }

    private fun start(host: String?) {
        if (worker?.isAlive == true || !video.holder.surface.isValid) return
        stopped = false
        video.keepScreenOn = true
        val surface = video.holder.surface
        worker = thread {
            try {
                val caps = decoder.getCapabilitiesForType(AVC).videoCapabilities
                val width = caps.supportedWidths.upper
                val height = caps.getSupportedHeightsFor(width).upper
                val fps = caps.getSupportedFrameRatesFor(1280,720).upper
                val freq = applicationContext.getSystemService(WifiManager::class.java).connectionInfo.frequency
                val info = "${Build.MODEL} API${Build.VERSION.SDK_INT} ${decoder.name} maxWidthSize=${width}x$height max720pFps=$fps wifiMHz=$freq"
                File(folder,"device.txt").writeText(info)
                report(info)
                if (host == null) {
                    DataInputStream(File(folder,"sample.kk").inputStream().buffered()).use {
                        play(it, null, 90, surface)
                    }
                } else receive(host,surface)
            } catch (e: Exception) {
                Log.e("KkaepKitR0","probe",e)
                report("중단 · ${e.message}")
            } finally {
                listener = null
                client = null
                runOnUiThread { video.keepScreenOn = false }
            }
        }
    }

    private fun receive(host: String, surface: android.view.Surface) {
        require(host.matches(Regex("[0-9]{1,3}([.][0-9]{1,3}){3}"))) { "PC IPv4 주소 확인" }
        val peer = InetAddress.getByName(host)
        require(peer.isSiteLocalAddress)
        val cm = getSystemService(ConnectivityManager::class.java)
        val network = cm.activeNetwork
        require(cm.getNetworkCapabilities(network)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true)
        val local = cm.getLinkProperties(network)!!.linkAddresses.map { it.address }
            .first { it is Inet4Address && it.isSiteLocalAddress }
        ServerSocket().use { server ->
            listener = server
            check(!stopped)
            server.reuseAddress = true
            server.bind(InetSocketAddress(local,8421),1)
            server.soTimeout = 60000
            report("대기 중 · ${local.hostAddress}")
            server.accept().use { socket ->
                client = socket
                server.close()
                check(!stopped && socket.inetAddress == peer)
                socket.soTimeout = 8000
                socket.tcpNoDelay = true
                val input = DataInputStream(socket.getInputStream().buffered())
                val output = DataOutputStream(socket.getOutputStream())
                val (rtt,offset) = List(8) {
                    val before = micros()
                    output.writeBytes("KK00")
                    val pc = input.readLong()
                    val after = micros()
                    (after-before) to ((after+before)/2-pc)
                }.minBy { it.first }
                report("수신 중 · RTT ${rtt}µs")
                File(folder,"sync.txt").writeText("rtt_us=$rtt offset_us=$offset")
                val count = input.readInt()
                require(count == 900 || count == 18900)
                play(input,offset,count,surface)
            }
        }
    }

    private fun play(input: DataInputStream, offset: Long?, count: Int, surface: android.view.Surface) {
        val codec = MediaCodec.createByCodecName(decoder.name)
        val rendered = ConcurrentHashMap<Long,Long>()
        val decoded = mutableMapOf<Long,Long>()
        val frames = mutableListOf<LongArray>()
        try {
            val format = MediaFormat.createVideoFormat(AVC,1280,720)
            format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 2097152)
            codec.configure(format, surface, null, 0)
            codec.setOnFrameRenderedListener({ _, pts, time -> rendered[pts] = time/1000 },Handler(mainLooper))
            codec.start()
            val info = MediaCodec.BufferInfo()
            val buffer = ByteArray(2097152)
            val origin = micros()
            var queued = 0
            var eos = false
            var last = origin
            while (!stopped) {
                check(micros()-last < 10000000) { "디코더 시간 초과" }
                val index = if (!eos) codec.dequeueInputBuffer(1000) else -1
                if (index >= 0) {
                    if (queued == count) {
                        codec.queueInputBuffer(index,0,0,queued*33333L,MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                        eos = true
                    } else {
                        val size = input.readInt()
                        require(size in 1..buffer.size)
                        val start = input.readLong()
                        val sent = input.readLong()
                        input.readFully(buffer,0,size)
                        val received = micros()
                        val pts = queued*33333L
                        if (offset == null) Thread.sleep(((origin+pts-micros())/1000).coerceAtLeast(0))
                        codec.getInputBuffer(index)!!.apply { clear(); put(buffer,0,size) }
                        frames.add(longArrayOf(pts,start,sent,received,micros()))
                        codec.queueInputBuffer(index,0,size,pts,0)
                        queued++
                    }
                }
                while (true) {
                    val out = codec.dequeueOutputBuffer(info, if (eos) 10000 else 1000)
                    if (out < 0) break
                    last = micros()
                    if (info.size > 0) decoded[info.presentationTimeUs] = last
                    codec.releaseOutputBuffer(out, info.size > 0)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                }
                if (eos && info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
            }
            check(!stopped)
            Thread.sleep(500)
            val mode = if (offset == null) "local" else "wifi"
            File(folder,"$mode.csv").printWriter().use { log ->
                log.println("id,pts_us,receive_us,queue_us,decoded_us,render_us,transport_us,total_us")
                frames.forEachIndexed { i, f ->
                    val pts = f[0]
                    val display = rendered[pts]
                    val transit = offset?.let { f[3]-f[2]-it }
                    val total = if (offset != null && display != null) display-f[1]-offset else null
                    log.println(listOf(i,pts,f[3],f[4],decoded[pts],display,transit,total).joinToString(","){ it?.toString().orEmpty() })
                }
            }
            report("$mode · 입력 $queued · 디코딩 ${decoded.size} · 표시 ${rendered.size}")
        } finally {
            codec.release()
        }
    }
}
