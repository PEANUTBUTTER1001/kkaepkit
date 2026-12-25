package dev.kkaepkit

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import kotlin.concurrent.thread
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

class MainActivity: ComponentActivity() {
    private var link: Link? = null
    private var screen by mutableStateOf(Screen("address"))
    private var address by mutableStateOf("")
    private var inForeground by mutableStateOf(false)
    override fun onStart(){super.onStart();inForeground=true}
    override fun onStop(){link?.clearTaps();inForeground=false;super.onStop()}
    private fun cancel() {
        val active = link
        link = null
        screen = Screen("address")
        thread { active?.stop() }
    }
    override fun onDestroy() { cancel(); super.onDestroy() }

    private fun connect(saved:String?=null) {
        if(saved!=null) address=saved
        val host = address.trim()
        if (!validPcAddress(host)) {
            screen=Screen("error",message="PC 주소를 확인해 주세요.")
            return
        }
        cancel()
        lateinit var current: Link
        current=Link(applicationContext) { result ->
            runOnUiThread { if (link===current) screen=result }
        }
        link=current
        screen=Screen("busy")
        thread { current.connect(host,savedOnly=saved!=null) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Keep a stale remote frame out of the Android task switcher.
        if (android.os.Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false)
        setContent {
            val dark=isSystemInDarkTheme()
            val bg=if(dark) Color(0xff151c20) else Color(0xfffbfcfd)
            val ink=if(dark) Color(0xffeaf0f3) else Color(0xff131a1f)
            val secondary=if(dark) Color(0xffb4c0c7) else Color(0xff46535c)
            val line=if(dark) Color(0xff73828c) else Color(0xff7a8791)
            val bad=if(dark) Color(0xffff948a) else Color(0xffae231b)
            val shape=RoundedCornerShape(7.dp)
            @Composable fun label(text:String,size:Float=14.5f,color:Color=ink,bold:Boolean=false) {
                BasicText(text,style=TextStyle(fontSize=size.sp,color=color,
                    lineHeight=(size*1.3f).sp,fontWeight=if(bold)FontWeight.SemiBold else FontWeight.Normal))
            }
            @Composable fun title(text:String) {
                BasicText(text,style=TextStyle(fontSize=28.sp,color=ink,lineHeight=34.sp,
                    letterSpacing=(-0.7).sp,fontWeight=FontWeight.Bold))
            }
            @Composable fun action(text:String,primary:Boolean=false,click:()->Unit) {
                BasicText(text, Modifier.fillMaxWidth().heightIn(min=48.dp)
                    .background(if(primary) ink else bg,shape).border(1.dp,if(primary)ink else line,shape)
                    .clickable(role=Role.Button,onClick=click).padding(12.dp),
                    style=TextStyle(fontSize=14.5.sp,color=if(primary)bg else ink,
                        fontWeight=FontWeight.SemiBold,textAlign=TextAlign.Center))
            }
            val current=screen
            BackHandler(current.stage!="address") { cancel() }
            Column(Modifier.fillMaxSize().background(bg).systemBarsPadding().imePadding()
                .verticalScroll(rememberScrollState()).padding(horizontal=22.dp,vertical=26.dp),
                verticalArrangement=Arrangement.spacedBy(20.dp)) {
                when(current.stage) {
                    "compare","waiting" -> {
                        title("PC에도 같은 숫자가\n보이나요?")
                        BasicText(current.code,style=TextStyle(fontSize=38.sp,color=ink,
                            letterSpacing=2.28.sp,fontWeight=FontWeight.Bold))
                        if(current.stage=="waiting") {
                            label("PC에서 연결을 허용하면 시작돼요.")
                            action("취소"){cancel()}
                        } else Column(verticalArrangement=Arrangement.spacedBy(9.dp)) {
                            action("숫자가 같아요",true) {
                                screen=current.copy(stage="waiting")
                                link?.confirmed=true
                            }
                            action("숫자가 달라요"){cancel()}
                        }
                    }
                    "online" -> {
                        if (inForeground && current.video=="ready") {
                            link?.let { active -> key(active,current.epoch) { VideoPanel(active,current.epoch,current.overlay,current.pieces) } }
                        } else label(when(current.video){
                            "denied" -> "화면 보기 권한이 없어요."
                            "min" -> "창이 최소화됐어요"
                            "closed" -> "창이 닫혔어요. PC에서 다른 창을 골라 주세요."
                            "outside" -> "선택 영역이 창 밖에 있어요."
                            "locked","hidden" -> "화면을 가렸어요."
                            "unsupported" -> "PC에서 화면 압축을 시작하지 못했어요."
                            else -> "PC의 화면 조각에서 창 고르기를 눌러 주세요."
                        },16f,secondary)
                        if(current.mask and 2==0) {
                            label("이 휴대폰은 조작이 꺼져 있어요. PC의 기기와 권한에서 허용해 주세요.",13f,bad)
                        } else if(inForeground && current.revision!=0L){
                            key(current.revision) {
                                ButtonDeck(current,ink,bg){ i -> link?.tap(current.revision,i)==true }
                            }
                        } else if(inForeground) label("PC 잠금을 해제해 주세요.")
                        title("연결됨")
                        label(address,18f)
                        for((i,name) in listOf("화면 보기","조작").withIndex()) {
                            label(name + if (current.mask and (1 shl i)!=0) " · 허용" else " · 권한 없음")
                        }
                        action("연결 끊기"){cancel()}
                    }
                    "forget" -> {
                        title("PC 등록을 지울까요?")
                        label(address)
                        val context=LocalContext.current
                        action("등록 해제",true) {
                            runCatching { Link(context){}.forget(address) }
                                .onSuccess { cancel() }
                                .onFailure { screen=Screen("error",message="등록 정보를 확인해 주세요.") }
                        }
                        action("취소"){cancel()}
                    }
                    else -> {
                        title("어느 PC에\n연결할까요?")
                        if(current.stage!="busy"){
                            val saved by produceState<List<String>?>(emptyList(),current.stage){
                                value=withContext(Dispatchers.IO){
                                    runCatching { Link(applicationContext){}.savedAddresses() }.getOrNull()
                                }
                            }
                            if(saved==null) label("저장한 PC 정보를 읽지 못했어요.",13f,bad)
                            if(!saved.isNullOrEmpty()) Column(verticalArrangement=Arrangement.spacedBy(8.dp)){
                                label("저장한 PC",13f,secondary,true)
                                for(host in saved.orEmpty()){
                                    Row(Modifier.fillMaxWidth().border(1.dp,line,shape)
                                        .clickable(role=Role.Button,onClickLabel="연결"){ connect(host) }
                                        .padding(12.dp),
                                        verticalAlignment=androidx.compose.ui.Alignment.CenterVertically,
                                        horizontalArrangement=Arrangement.spacedBy(8.dp)){
                                        Column(Modifier.weight(1f)){
                                            label(host,16f,ink,true)
                                            label("등록됨",13f,secondary)
                                        }
                                        BasicText("연결",Modifier.background(ink,shape).padding(16.dp,10.dp),
                                            style=TextStyle(color=bg,fontWeight=FontWeight.SemiBold,fontSize=14.sp))
                                    }
                                }
                            }
                        }
                        Column(verticalArrangement=Arrangement.spacedBy(5.dp)) {
                            label("PC 주소 직접 입력",13f,secondary,true)
                            BasicTextField(address,{address=it.take(15)},Modifier.fillMaxWidth()
                                .semantics { contentDescription="PC 주소 직접 입력" }
                                .border(1.dp,line,shape).heightIn(min=40.dp).padding(11.dp,8.dp),
                                enabled=current.stage!="busy",singleLine=true,textStyle=TextStyle(color=ink,fontSize=14.5.sp),
                                cursorBrush=SolidColor(ink),keyboardOptions=KeyboardOptions(keyboardType=KeyboardType.Decimal))
                            if(current.message.isEmpty()) label("PC의 KkaepKit › 기기와 권한 › 휴대폰 추가에서 볼 수 있어요.",13f,secondary)
                            else label(current.message,13f,bad)
                        }
                        if(current.stage=="busy") {
                            label("PC를 찾는 중")
                            action("취소"){cancel()}
                        } else {
                            action("연결하기"){connect()}
                            if(current.stage=="error" && address.isNotEmpty()) action("PC 등록 해제"){screen=Screen("forget")}
                        }
                    }
                }
            }
        }
    }
}
