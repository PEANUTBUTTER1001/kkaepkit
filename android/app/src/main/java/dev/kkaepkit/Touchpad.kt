package dev.kkaepkit

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import androidx.compose.ui.window.Dialog
import androidx.core.content.edit
import kotlin.math.roundToInt

// The first tap is sent immediately. Windows sees exactly two pairs for a double tap.
internal class PadMotion(private val emit:(Int,Int,Int,Long)->Boolean){
    private val frames=kotlinx.coroutines.channels.Channel<Unit>(kotlinx.coroutines.channels.Channel.CONFLATED)
    suspend fun dispatch(){
        for(signal in frames)withFrameNanos{flush()}
    }
    private var kind=0
    private var pending=Offset.Zero
    private var moveRemainder=Offset.Zero
    private var wheelRemainder=Offset.Zero
    private var first=0L
    private var lastTap:Long?=null
    var busy by mutableStateOf(false)
    private fun send(type:Int,x:Int=0,y:Int=0,time:Long=System.nanoTime()/1000){
        busy=!emit(type,x,y,time)
    }
    fun flush(){
        if(first==0L)return
        val delta=pending+if(kind==0)moveRemainder else wheelRemainder
        val x=delta.x.toInt().coerceIn(-8192,8192)
        val y=delta.y.toInt().coerceIn(-8192,8192)
        val rem=Offset(delta.x%1f,delta.y%1f)
        if(kind==0)moveRemainder=rem else wheelRemainder=rem
        if(x!=0 || y!=0)send(kind,x,y,first)
        pending=Offset.Zero
        first=0
    }
    fun move(type:Int,delta:Offset){
        if(type!=kind)flush()
        lastTap=null
        kind=type
        if(first==0L)first=System.nanoTime()/1000
        pending+=delta
        frames.trySend(Unit)
    }
    fun click(right:Boolean){
        flush()
        send(if(right)3 else 2)
    }
    fun tap(right:Boolean,down:Long,up:Long){
        val double=!right && lastTap?.let{down-it in 0..300}==true
        lastTap=if(right || double)null else up
        click(right)
    }
}

private fun Modifier.gestures(motion:PadMotion,bar:Boolean,speed:Int)=pointerInput(motion,bar,speed){
    awaitEachGesture {
        val down=awaitFirstDown()
        down.consume()
        var fingers=1
        var moved=false
        var stopped=false
        var delta=Offset.Zero
        var travel=0f
        while(true){
            val e=awaitPointerEvent()
            if(e.changes.any{it.isConsumed})break
            val count=e.changes.count{it.pressed}
            if(count>2 || (bar && count>1))stopped=true
            if(count>fingers){
                if(moved)travel=8f
                fingers=count
                delta=Offset.Zero
            }
            if(!stopped && e.changes.size==fingers && e.changes.all{it.previousPressed}){
                val step=e.changes.fold(Offset.Zero){d,c->d+c.positionChange()}/(density*fingers)
                travel+=e.changes.maxOf{it.positionChange().getDistance()}/density
                delta+=step
                if(bar || travel>=8 || e.changes.first().uptimeMillis-down.uptimeMillis>350){
                    moved=true
                    if(delta!=Offset.Zero){
                        when{
                            bar->motion.move(1,Offset(0f,delta.y*3f))
                            fingers==2->motion.move(1,delta * -2f)
                            else->motion.move(0,delta*(1.7f*speed/100f))
                        }
                        delta=Offset.Zero
                    }
                }
            }
            e.changes.forEach{ it.consume() }
            if(count==0){
                val end=e.changes.last().uptimeMillis
                if(!bar && !stopped && !moved && travel<8 && end-down.uptimeMillis<=350)
                    motion.tap(fingers==2,down.uptimeMillis,end)
                break
            }
            // After either finger lifts, ignore the remaining finger until release.
            if(count<fingers && moved)stopped=true
            if(count<fingers && !moved) {
                // A staggered two-finger tap is valid, a renewed contact is not.
                val rest=e.changes.firstOrNull{it.pressed} ?: break
                while(true){
                    val tail=awaitPointerEvent()
                    if(tail.changes.size!=1)break
                    val c=tail.changes.single()
                    if(c.id!=rest.id || c.isConsumed)break
                    travel+=c.positionChange().getDistance()/density
                    c.consume()
                    if(!c.pressed){
                        if(!bar && !stopped && travel<8 && c.uptimeMillis-down.uptimeMillis<=350)
                            motion.tap(true,down.uptimeMillis,c.uptimeMillis)
                        break
                    }
                }
                break
            }
        }
    }
}

@Composable
internal fun Touchpad(link:Link,s:Screen,foreground:Boolean,ink:Color,bg:Color,muted:Color,line:Color,bad:Color){
    val context=LocalContext.current
    val prefs=remember{context.getSharedPreferences("touchpad",0)}
    var speed by remember{mutableIntStateOf(prefs.getInt("speed",100).coerceIn(30,250))}
    var settings by remember{mutableStateOf(false)}
    val reason=when{
        !foreground -> "지금은 사용할 수 없어요"
        !s.pad -> "PC 앱을 업데이트해 주세요."
        s.mask and 2==0 -> "PC 기기와 권한에서 조작을 허용해 주세요."
        s.revision==0L -> "PC 잠금을 해제해 주세요."
        else -> ""
    }
    val active=reason.isEmpty() && !settings
    val motion=remember(link,active){PadMotion(link::pointer)}
    DisposableEffect(motion){onDispose{link.clearPad()}}
    LaunchedEffect(motion){if(active)motion.dispatch()}
    val inset=if(isSystemInDarkTheme())Color(0xff202a2f) else Color(0xffeef2f4)
    @Composable fun label(t:String,c:Color=muted,size:Int=13){
        BasicText(t,style=TextStyle(color=c,fontSize=size.sp,textAlign=TextAlign.Center))
    }
    @Composable fun button(text:String,mod:Modifier,enabled:Boolean=true,click:()->Unit){
        Box(mod.heightIn(min=46.dp).border(1.dp,line,RoundedCornerShape(7.dp))
            .clickable(enabled=enabled,role=Role.Button,onClick=click).padding(8.dp),contentAlignment=Alignment.Center){
            BasicText(text,style=TextStyle(color=if(enabled)ink else muted,fontSize=14.sp,fontWeight=FontWeight.SemiBold))
        }
    }
    fun Modifier.zone(bar:Boolean):Modifier {
        val shape=RoundedCornerShape(9.dp)
        val zone=this.background(if(active)inset else bg,shape).border(1.dp,line,shape)
            .semantics{
                contentDescription=if(bar)"스크롤. 방향키로 상하좌우 스크롤" else "터치패드. 방향키로 이동, Enter로 클릭"
                if(!active)disabled()
            }
        if(!active)return zone
        return zone.onKeyEvent{
            if(it.type!=KeyEventType.KeyDown)return@onKeyEvent false
            val d=when(it.key){
                Key.DirectionUp->Offset(0f,-1f)
                Key.DirectionDown->Offset(0f,1f)
                Key.DirectionLeft->Offset(-1f,0f)
                Key.DirectionRight->Offset(1f,0f)
                Key.Enter,Key.NumPadEnter->{
                    if(!bar && it.nativeKeyEvent.repeatCount==0)motion.click(false)
                    return@onKeyEvent !bar
                }
                else->return@onKeyEvent false
            }
            motion.move(if(bar)1 else 0,d*(if(bar)60f else 14f*speed/100f))
            true
        }.focusable().systemGestureExclusion().gestures(motion,bar,speed)
    }
    Column(Modifier.fillMaxSize().padding(10.dp),verticalArrangement=Arrangement.spacedBy(8.dp)){
        Row(Modifier.weight(1f).fillMaxWidth(),horizontalArrangement=Arrangement.spacedBy(7.dp)){
            Box(Modifier.weight(1f).fillMaxHeight().heightIn(min=110.dp).zone(false).padding(8.dp),contentAlignment=Alignment.Center){
                label(reason.ifEmpty{"밀어서 커서 이동\n톡 눌러 클릭"})
            }
            Column(Modifier.width(44.dp).fillMaxHeight().zone(true).padding(vertical=4.dp),
                verticalArrangement=Arrangement.SpaceBetween,horizontalAlignment=Alignment.CenterHorizontally){
                Glyph("M6 15l6-6 6 6",muted)
                label("스\n크\n롤")
                Glyph("M6 9l6 6 6-6",muted)
            }
        }
        Row(Modifier.fillMaxWidth(),horizontalArrangement=Arrangement.spacedBy(7.dp)){
            button("왼쪽 클릭",Modifier.weight(1f),active){motion.click(false)}
            button("오른쪽 클릭",Modifier.weight(1f),active){motion.click(true)}
        }
        Row(Modifier.fillMaxWidth(),verticalAlignment=Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(8.dp)){
            button("설정",Modifier.width(96.dp)){settings=true}
            label(if(motion.busy)"입력이 밀렸어요." else s.feedback.ifEmpty{"커서 속도 $speed%"},
                if(motion.busy || s.feedback.isNotEmpty())bad else muted)
        }
    }
    if(settings)Dialog(onDismissRequest={settings=false}){
        var value by remember{mutableIntStateOf(speed)}
        Column(Modifier.fillMaxWidth().background(bg,RoundedCornerShape(14.dp)).padding(18.dp),
            verticalArrangement=Arrangement.spacedBy(14.dp)){
            label("마우스 설정",ink,19)
            label("커서 속도  $value%",ink,15)
            fun change(v:Float){value=((v/10f).roundToInt()*10).coerceIn(30,250)}
            val thumb=with(LocalDensity.current){10.dp.toPx()}
            Box(Modifier.fillMaxWidth().height(46.dp).semantics{
                contentDescription="커서 속도"
                stateDescription="$value%"
                progressBarRangeInfo=ProgressBarRangeInfo(value.toFloat(),30f..250f,21)
                setProgress{change(it);true}
            }.onKeyEvent{
                if(it.type!=KeyEventType.KeyDown)false else when(it.key){
                    Key.DirectionLeft->{change(value-10f);true}
                    Key.DirectionRight->{change(value+10f);true}
                    else->false
                }
            }.focusable().pointerInput(Unit){
                awaitEachGesture {
                    val down=awaitFirstDown()
                    fun update(x:Float){change(30f+220f*(x-thumb)/(size.width-2*thumb).coerceAtLeast(1f))}
                    update(down.position.x);down.consume()
                    do{
                        val event=awaitPointerEvent()
                        val finger=event.changes.firstOrNull{it.id==down.id} ?: break
                        update(finger.position.x);finger.consume()
                    }while(finger.pressed)
                }
            }){
                Canvas(Modifier.fillMaxSize()){
                    val x=thumb+(size.width-2*thumb)*(value-30)/220f
                    drawLine(line,Offset(thumb,center.y),Offset(size.width-thumb,center.y),4.dp.toPx())
                    drawLine(ink,Offset(thumb,center.y),Offset(x,center.y),4.dp.toPx())
                    drawCircle(ink,thumb,Offset(x,center.y))
                }
            }
            Row(horizontalArrangement=Arrangement.spacedBy(8.dp)){
                button("취소",Modifier.weight(1f)){settings=false}
                button("저장",Modifier.weight(1f)){
                    speed=value;prefs.edit { putInt("speed",value) };settings=false
                }
            }
        }
    }
}
