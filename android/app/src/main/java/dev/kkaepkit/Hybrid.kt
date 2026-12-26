package dev.kkaepkit

import androidx.compose.foundation.*
import androidx.compose.foundation.selection.*
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.zIndex
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import kotlin.math.roundToInt

private fun videoMessage(status:String)=when(status){
    "denied" -> "화면 보기 권한이 없어요."
    "min" -> "창이 최소화됐어요"
    "closed" -> "PC에서 창을 다시 골라 주세요."
    "outside" -> "선택 영역이 창 밖에 있어요."
    "locked","hidden" -> "화면을 가렸어요."
    "unsupported" -> "PC에서 화면 압축을 시작하지 못했어요."
    else -> "PC의 화면 조각에서 창 고르기를 눌러 주세요."
}

@Composable
internal fun Hybrid(link:Link,s:Screen,foreground:Boolean,address:String,
                    ink:Color,bg:Color,muted:Color,line:Color,bad:Color,mouse:Boolean,
                    selectMouse:(Boolean)->Unit,disconnect:()->Unit){
    androidx.activity.compose.BackHandler(mouse){link.clearPad();selectMouse(false)}
    Column(Modifier.fillMaxSize().background(bg).systemBarsPadding()){
        Row(Modifier.zIndex(1f).fillMaxWidth().background(bg).padding(horizontal=12.dp),verticalAlignment=Alignment.CenterVertically){
            BasicText(if(mouse)"터치패드" else "함께 보기",Modifier.weight(1f),
                style=TextStyle(fontSize=18.sp,fontWeight=FontWeight.Bold,color=ink))
            BasicText("연결 끊기",Modifier.clickable(role=Role.Button,onClick=disconnect)
                .padding(vertical=14.dp,horizontal=6.dp),style=TextStyle(color=muted,fontSize=13.sp))
        }
        Row(Modifier.fillMaxWidth().background(bg).zIndex(1f).selectableGroup()){
            listOf("화면","마우스").forEachIndexed { index,title ->
                val active=mouse==(index==1)
                Column(Modifier.weight(1f).selectable(active,role=Role.Tab){
                    if(!active){link.clearTaps();selectMouse(index==1)}
                },horizontalAlignment=Alignment.CenterHorizontally){
                    BasicText(title,Modifier.padding(vertical=10.dp),style=TextStyle(
                        fontSize=14.sp,color=if(active)ink else muted,fontWeight=FontWeight.SemiBold))
                    Box(Modifier.fillMaxWidth().height(2.dp).background(if(active)ink else Color.Transparent))
                }
            }
        }
        if(mouse) Touchpad(link,s,foreground,ink,bg,muted,line,bad)
        else BoxWithConstraints(Modifier.fillMaxSize()){
            val available=(maxHeight-20.dp).coerceAtLeast(1.dp)
            val pixels=with(LocalDensity.current){available.toPx()}
            val adjustable=foreground && s.mask and 1!=0 && s.video!="locked"
            var drag by remember(s.epoch,s.ratio,adjustable){mutableStateOf<Float?>(null)}
            var busy by remember(s.ratio,s.epoch){mutableStateOf(false)}
            val percent=drag ?: s.ratio.toFloat()
            // Keep the transport dimensions stable until PC confirmation.
            val aspect=(maxWidth.value/(available.value*s.ratio/100f)).coerceIn(.5625f,1.7777f)
            fun commit(value:Float):Boolean {
                val n=value.roundToInt().coerceIn(25,75)
                drag=null
                if(!adjustable || n==s.ratio)return false
                busy=!link.resize(s.epoch,s.ratio,n)
                return !busy
            }
            Column(Modifier.fillMaxSize()){
                Box(Modifier.fillMaxWidth().height(available*(percent/100f)).clipToBounds().background(Color.Black),
                    contentAlignment=Alignment.Center){
                    if(foreground && s.video=="ready"){
                        key(link,s.epoch,aspect){ VideoPanel(link,s.epoch,s.overlay,s.pieces,aspect) }
                    } else BasicText(if(foreground)videoMessage(s.video) else "화면을 가렸어요.",
                        Modifier.padding(12.dp),style=TextStyle(color=Color.White,fontSize=14.sp,textAlign=TextAlign.Center))
                }
                Box(Modifier.fillMaxWidth().height(20.dp).background(bg)
                    .semantics {
                        contentDescription="화면과 버튼 비율"
                        progressBarRangeInfo=ProgressBarRangeInfo(percent,25f..75f,49)
                        stateDescription="화면 "+percent.roundToInt()+"%"
                        if(adjustable)setProgress { commit(it) } else disabled()
                    }
                    .onKeyEvent { e ->
                        if(e.type!=KeyEventType.KeyDown)false else when(e.key){
                            Key.DirectionUp,Key.DirectionLeft -> commit(percent-2f)
                            Key.DirectionDown,Key.DirectionRight -> commit(percent+2f)
                            else -> false
                        }
                    }.focusable(adjustable)
                    .pointerInput(s.ratio,s.epoch,adjustable,pixels){
                        if(adjustable)detectVerticalDragGestures(
                            onDragStart={ drag=s.ratio.toFloat() },
                            onDragCancel={drag=null},
                            onDragEnd={drag?.let{commit(it)}}
                        ){ change,dy ->
                            change.consume()
                            drag=((drag ?: s.ratio.toFloat())+dy*100f/pixels).coerceIn(25f,75f)
                        }
                    },contentAlignment=Alignment.Center){
                    Box(Modifier.size(46.dp,5.dp).background(if(drag==null)line else ink,RoundedCornerShape(3.dp)))
                    if(drag!=null)BasicText(percent.roundToInt().toString()+"%",Modifier.align(Alignment.CenterEnd).padding(end=12.dp),
                        style=TextStyle(color=ink,fontSize=12.sp))
                }
                Column(Modifier.fillMaxWidth().weight(1f).background(bg).verticalScroll(rememberScrollState())
                    .padding(horizontal=10.dp,vertical=9.dp),verticalArrangement=Arrangement.spacedBy(9.dp)){
                    if(s.splitError || busy)BasicText("비율을 저장하지 못했어요. 다시 조절해 주세요.",style=TextStyle(color=bad,fontSize=13.sp))
                    if(s.mask and 2==0){
                        BasicText("이 휴대폰은 조작이 꺼져 있어요. PC의 기기와 권한에서 허용해 주세요.",style=TextStyle(color=bad,fontSize=13.sp))
                    } else if(foreground && s.revision!=0L){
                        key(link,s.revision){ButtonDeck(s,ink,bg,link::build){ i -> link.tap(s.revision,i) }}
                    } else if(foreground)BasicText("PC 잠금을 해제해 주세요.",style=TextStyle(color=muted,fontSize=14.sp))
                    BasicText("연결됨 · $address",style=TextStyle(color=muted,fontSize=13.sp))
                    for((i,name) in listOf("화면 보기","조작").withIndex()){
                        BasicText(name+if(s.mask and (1 shl i)!=0)" · 허용" else " · 권한 없음",
                            style=TextStyle(color=muted,fontSize=13.sp))
                    }
                }
            }
        }
    }
}
