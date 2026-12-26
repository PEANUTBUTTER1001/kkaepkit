package dev.kkaepkit

import androidx.compose.foundation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import org.json.JSONArray

data class Shortcut(val name:String,val icon:Int,val color:Int,val pressed:Int,val disabled:Int,
    val w:Int,val h:Int,val available:Boolean)

internal fun shortcuts(rows:JSONArray):List<Shortcut>{
    require(rows.length()<=64)
    return List(rows.length()){ i ->
        val row=rows.getJSONObject(i)
        fun number(k:String,max:Int)=row.getInt(k).also { require(it in 0..max) }
        Shortcut(row.getString("name").take(96), number("icon",20), number("color",5),
            number("pressed",5),number("disabled",5),number("w",4).coerceAtLeast(1),
            number("h",4).coerceAtLeast(1),row.getBoolean("available"))
    }
}

// Same 24-unit paths and palette as the developer profile.
private val icons=listOf(
    "M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6",
    "M9 7 4.5 11.5 9 16M5 11.5h9a5 5 0 0 1 0 10h-2",
    "M7 4.5v15l12-7.5z",
    "M6 6h12v12H6z",
    "M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10z",
    "M4 7h16M4 12h10M4 17h7M16 15l5 5M21 15l-5 5",
    "M4 5h11v9H4zM9 18h11V9",
    "M8 9h8v6a4 4 0 0 1-8 0zM9 9a3 3 0 0 1 6 0M4 12h4M16 12h4M5 6l3 3M19 6l-3 3M5 19l3-2.5M19 19l-3-2.5",
    "M10.5 5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM15 15l5 5",
    "M4 5h16v14H4zM7.5 9.5l3 2.5-3 2.5M13 15h3.5",
    "M9 9h11v11H9zM5 15H4V4h11v1",
    "M12 4a3 3 0 0 0-3 3v4a3 3 0 0 0 6 0V7a3 3 0 0 0-3-3zM6 11a6 6 0 0 0 12 0M12 17v3",
    "M5 9v6h4l5 4V5L9 9zM17 9a4 4 0 0 1 0 6",
    "M9 18V6l10-2v12M9 18a2.500 2.500 0 1 1-2.500-2.500M19 16a2.500 2.500 0 1 1-2.500-2.500",
    "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    "M3 6h7l2 2h9v11H3z",
    "M6 3h8l4 4v14H6zM14 3v4h4",
    "M8 7l-5 5 5 5M16 7l5 5-5 5",
    "M4 5h16v11H4zM12 16v4M8 20h8",
    "M13 3L5 14h6l-1 7 8-11h-6z",
    "M12 4l2 6 6 2-6 2-2 6-2-6-6-2 6-2z"
)
private val light=listOf(0xff46535c,0xff0b5fbf,0xff13693f,0xff7f5200,0xffae231b,0xffa3226b)
private val dark=listOf(0xffb4c0c7,0xff74b7ff,0xff62d491,0xfff3c04f,0xffff948a,0xffff92cb)

@Composable
internal fun ButtonDeck(screen:Screen,ink:Color,bg:Color,build:(BuildTask)->Boolean,send:(Int)->Boolean){
    val scale=LocalDensity.current.fontScale
    val colors=if(isSystemInDarkTheme())dark else light
    var busy by remember { mutableStateOf(false) }
    Column(verticalArrangement=Arrangement.spacedBy(8.dp)){
        screen.task?.let { BuildCard(it,ink,colors,build) }
        if(screen.buttons.isEmpty()) {
            BasicText("아직 버튼이 없어요.",style=TextStyle(color=ink,fontWeight=FontWeight.Bold))
            BasicText("자주 쓰는 동작을 PC에서 추가해 주세요.",style=TextStyle(color=ink,fontSize=13.sp))
        }
        BoxWithConstraints(Modifier.fillMaxWidth()){
            val columns=if(scale>1.4f)2 else if(scale>1.2f)3 else 4
            val width=(maxWidth-7.dp*(columns-1))/columns
            val height=72.dp*scale
            val occupied=mutableSetOf<Int>()
            var cursor=0
            screen.buttons.forEachIndexed { i,b ->
                val span=b.w.coerceAtMost(columns)
                while(cursor%columns+span>columns || (0 until span).any { cursor+it in occupied }) cursor++
                for(y in 0 until b.h)for(x in 0 until span)occupied.add(cursor+y*columns+x)
                val x=cursor%columns
                val y=cursor/columns
                cursor+=span
                val interaction=remember { MutableInteractionSource() }
                val down by interaction.collectIsPressedAsState()
                val tint=Color(colors[when{!b.available->b.disabled;down->b.pressed;else->b.color}])
                val shape=RoundedCornerShape(9.dp)
                val path=remember(b.icon){ PathParser().parsePathString(icons[b.icon]).toPath() }
                val offsetY=(height+7.dp)*y
                // Padding contributes to the scrollable extent of the parent.
                Box(Modifier.padding(start=(width+7.dp)*x,top=offsetY)){
                    Column(Modifier.size((width+7.dp)*span-7.dp,(height+7.dp)*b.h-7.dp)
                        .background(if(down)tint else if(b.available)lerp(bg,tint,.15f) else bg,shape)
                        .border(1.dp,lerp(bg,tint,.6f),shape)
                        .clickable(interactionSource=interaction,indication=null,enabled=b.available,role=Role.Button){
                            busy=!send(i)
                        }.padding(horizontal=3.dp,vertical=5.dp),
                        horizontalAlignment=Alignment.CenterHorizontally,
                        verticalArrangement=Arrangement.spacedBy(3.dp,Alignment.CenterVertically)){
                        Canvas(Modifier.size(19.5.dp)){
                            scale(size.width/24f,pivot=androidx.compose.ui.geometry.Offset.Zero){
                                drawPath(path,if(down)bg else tint,style=Stroke(1.8f,cap=StrokeCap.Round,join=StrokeJoin.Round))
                            }
                        }
                        BasicText(b.name,maxLines=2,overflow=androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                            style=TextStyle(color=if(down)bg else if(b.available)ink else tint,
                                fontWeight=FontWeight.Bold,fontSize=13.sp,lineHeight=15.sp,textAlign=TextAlign.Center))
                    }
                }
            }
        }
        val feedback=when{
            busy->"입력이 밀렸어요. 다시 눌러 주세요."
            screen.feedback.isNotEmpty()->screen.feedback
            screen.stage=="offline"->""
            screen.buttons.any{ !it.available }->"비활성 버튼은 PC에서 받는 창을 선택해 주세요."
            else->""
        }
        BasicText(feedback,style=TextStyle(color=ink,fontSize=13.sp))
    }
}

data class BuildTask(val version:Long,val state:String,val name:String,val ready:Boolean,val elapsed:Long,val typical:Long,val code:String)

@Composable
private fun BuildCard(t:BuildTask,ink:Color,colors:List<Long>,request:(BuildTask)->Boolean){
    val running=t.state=="run"
    val (label,icon,tone)=when(t.state){
        "run" -> Triple("빌드 중","M12 3a9 9 0 1 0 9 9",3)
        "ok" -> Triple("빌드 성공","M4.5 12.5l5 5 10-11",2)
        "fail" -> Triple("빌드 실패","M6 6l12 12M18 6 6 18",4)
        "stop" -> Triple("빌드 중지함","M6 6h12v12H6z",0)
        "unk" -> Triple("빌드 상태 확인 안 됨","M12 4 2.8 20h18.4zM12 10v4.5M12 17.4v.1",4)
        else -> Triple("빌드","M7 4.5v15l12-7.5z",0)
    }
    val color=if(tone==0)ink else Color(colors[tone])
    val inset=if(isSystemInDarkTheme())Color(0xff202a2f) else Color(0xffeef2f4)
    fun seconds(ms:Long)="${ms/1000}.${ms/100%10}초"
    val sub=when{
        !t.ready -> "PC 작업 기록에서 명령을 등록해 주세요."
        t.state=="fail" -> if(t.code=="") "PC에서 실행 설정을 확인해 주세요." else "종료 코드 ${t.code} · PC 작업 기록 확인"
        running && t.typical>0 -> "보통 "+seconds(t.typical)+if(t.elapsed>t.typical)"보다 오래 걸려요" else " 걸려요"
        else -> t.name
    }
    var busy by remember(t.version){mutableStateOf(false)}
    val shape=RoundedCornerShape(9.dp)
    Box(Modifier.fillMaxWidth().background(inset,shape)){
        Row(Modifier.fillMaxWidth().heightIn(min=72.dp).padding(12.dp,8.dp,8.dp,11.dp),verticalAlignment=Alignment.CenterVertically,
            horizontalArrangement=Arrangement.spacedBy(11.dp)){
            if(running){
                val trans=androidx.compose.animation.core.rememberInfiniteTransition()
                val angle by trans.animateFloat(0f,360f,infiniteRepeatable(tween(1000,easing=LinearEasing)))
                Canvas(Modifier.size(25.dp)){drawArc(color,angle,265f,false,style=Stroke(2.dp.toPx()))}
            } else {
                val path=remember(icon){PathParser().parsePathString(icon).toPath()}
                Canvas(Modifier.size(25.dp)){
                    scale(size.width/24f,pivot=androidx.compose.ui.geometry.Offset.Zero){
                        drawPath(path,color,style=Stroke(1.9f,cap=StrokeCap.Round,join=StrokeJoin.Round))
                    }
                }
            }
            Column(Modifier.weight(1f)){
                BasicText(label+if(t.state=="idle"||t.state=="unk")"" else " · "+seconds(t.elapsed),
                    style=TextStyle(color=color,fontSize=16.sp,fontWeight=FontWeight(750)))
                BasicText(if(busy)"요청이 밀렸어요. 다시 눌러 주세요." else sub,style=TextStyle(color=Color(colors[0]),fontSize=12.sp))
            }
            BasicText(if(running)"■ 중지" else if(t.state=="idle")"▷ 실행" else "▷ 다시",
                Modifier.background(if(running)inset else ink.copy(alpha=if(t.ready)1f else .3f),RoundedCornerShape(7.dp))
                    .border(1.dp,if(running)Color(colors[0]) else Color.Transparent,RoundedCornerShape(7.dp))
                    .clickable(enabled=t.ready,role=Role.Button){busy=!request(t)}.padding(10.dp),
                style=TextStyle(color=if(running)ink else if(isSystemInDarkTheme())Color.Black else Color.White,fontSize=13.sp,fontWeight=FontWeight.Bold))
        }
        if(running && t.typical>0)Box(Modifier.align(Alignment.BottomStart)
            .fillMaxWidth((t.elapsed.toFloat()/t.typical).coerceIn(0f,1f)).height(5.dp).background(color))
    }
}
