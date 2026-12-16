package dev.birlinn.compare.compose

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val titles = listOf("Salt and Stars", "The Long Crossing", "A Quiet Island", "Paper Moons",
    "North of June", "The Last Orchard", "Wild Harbour", "Blue Hour")
private val authors = listOf("Ada Reed", "Evan Grey", "Lina Park", "James Bell",
    "Mina Hart", "Owen Lee", "Ria Moss", "Leo Wells")
private val covers = listOf(Color(0xFF1B645B), Color(0xFF934839), Color(0xFF344B79), Color(0xFF6E426D))
private val ink = Color(0xFF112F39)
private val teal = Color(0xFF07594F)
private val muted = Color(0xFF536872)
private val shape = RoundedCornerShape(12.dp)

private class Book(val id: Int) {
    val title = titles[id % 8]
    val author = authors[id % 8]
    var read by mutableStateOf(id % 4 == 0)
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent { Shelf() }
    }
}

@Composable
private fun label(text: String, size: Int, color: Color, weight: Int = 400) {
    BasicText(text, style = TextStyle(color = color, fontSize = size.sp, fontWeight = FontWeight(weight)))
}

@Composable
private fun Shelf() {
    val books = remember { List(10000) { Book(it) } }
    var finished by remember { mutableIntStateOf(2500) }
    var search by remember { mutableStateOf("") }
    var filter by remember { mutableIntStateOf(0) }
    val list = rememberLazyListState()
    val visible = remember(search, filter, finished) {
        val q = search.trim()
        if (q.isEmpty() && filter == 0) books else books.filter {
            (filter == 0 || it.read == (filter == 2)) &&
                (q.isEmpty() || it.title.contains(q, true) || it.author.contains(q, true))
        }
    }
    Column(Modifier.fillMaxSize().background(Color(0xFFF8FAF9)).safeDrawingPadding()
        .padding(start = 20.dp, end = 20.dp, top = 16.dp), Arrangement.spacedBy(12.dp)) {
        Row(Modifier.fillMaxWidth().height(40.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            label("Reading list", 28, ink, 700)
            label("$finished read", 15, teal, 600)
        }
        BasicTextField(search, { search = it; list.requestScrollToItem(0) },
            Modifier.fillMaxWidth().height(50.dp).background(Color.White, shape)
                .border(1.dp, Color(0xFF74868A), shape).padding(horizontal = 14.dp)
                .semantics { contentDescription = "Search books" },
            singleLine = true, textStyle = TextStyle(color = ink, fontSize = 16.sp),
            decorationBox = { input ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (search.isEmpty()) label("Search books", 16, muted)
                    input()
                }
            })
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("All", "To read", "Finished").forEachIndexed { i, title ->
                val active = i == filter
                Box(Modifier.weight(1f).height(48.dp).background(if (active) teal else Color(0xFFE2EEE9), shape)
                    .semantics { selected = active }
                    .clickable(role = Role.Button) { filter = i; list.requestScrollToItem(0) }, Alignment.Center) {
                    label(title, 15, if (active) Color.White else teal, 600)
                }
            }
        }
        if (visible.isEmpty()) label("No matching books", 16, muted)
        LazyColumn(state = list) {
            items(visible, key = { it.id }) { b ->
                Row(Modifier.fillMaxWidth().height(80.dp).padding(horizontal = 4.dp)
                    .semantics { contentDescription = "${b.id + 1}. ${b.title}, ${b.author}"; selected = b.read }
                    .clickable(role = Role.Button) {
                        b.read = !b.read
                        finished += if (b.read) 1 else -1
                    }, Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                    Box(Modifier.size(46.dp, 58.dp).background(covers[b.id % 4], RoundedCornerShape(6.dp))) {
                        Box(Modifier.width(5.dp).fillMaxHeight().background(ink))
                        Box(Modifier.fillMaxSize().padding(start = 5.dp), Alignment.Center) {
                            label("${b.id + 1}", 12, Color.White, 600)
                        }
                    }
                    Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                        label(b.title, 17, ink, 700)
                        label(b.author, 14, muted)
                    }
                    label(if (b.read) "Read" else "To read", 14, if (b.read) teal else muted, 600)
                }
            }
        }
    }
}
