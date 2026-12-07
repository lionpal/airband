package dev.airband.app

// How each of his computers is drawn, as he chose it (RadioModel+Computers.swift `glyph`, PicturePicker.swift). The
// iPhone's own drawings are the same here (res/drawable/picture_*, from its asset catalogue); where the iPhone uses
// a system symbol, Android's nearest one stands in.

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import uniffi.airband_radio.ComputerPicture
import uniffi.airband_radio.ComputerPicture.*
import uniffi.airband_radio.computerPictures

private fun drawn(p: ComputerPicture): Int? = when (p) {
    TOWER -> R.drawable.picture_computer_tower
    CAT -> R.drawable.picture_face_cat
    ALIEN -> R.drawable.picture_face_alien
    FOX -> R.drawable.picture_face_fox
    PANDA -> R.drawable.picture_face_panda
    OWL -> R.drawable.picture_face_owl
    FROG -> R.drawable.picture_face_frog
    OCTOPUS -> R.drawable.picture_octopus
    GHOST -> R.drawable.picture_face_ghost
    ROBOT -> R.drawable.picture_face_robot
    SKULL -> R.drawable.picture_face_skull
    SMILEY -> R.drawable.picture_face_smiley
    ROCKET -> R.drawable.picture_rocket
    UFO -> R.drawable.picture_ufo
    PLANET -> R.drawable.picture_planet
    FLOWER -> R.drawable.picture_flower
    MUSHROOM -> R.drawable.picture_mushroom
    CACTUS -> R.drawable.picture_cactus
    PIZZA -> R.drawable.picture_pizza
    DONUT -> R.drawable.picture_donut
    GEM -> R.drawable.picture_gem
    ANCHOR -> R.drawable.picture_anchor
    else -> null
}

private fun symbol(p: ComputerPicture): ImageVector = when (p) {
    LAPTOP -> Icons.Outlined.Laptop
    MINI -> Icons.Outlined.Router
    STUDIO -> Icons.Outlined.Inventory2
    IMAC -> Icons.Outlined.DesktopMac
    PRO -> Icons.Outlined.PhoneAndroid
    PC -> Icons.Outlined.Computer
    SERVER -> Icons.Outlined.Dns
    CHIP -> Icons.Outlined.Memory
    PAW -> Icons.Outlined.Pets
    GAME -> Icons.Outlined.SportsEsports
    FLAME -> Icons.Outlined.LocalFireDepartment
    BOLT -> Icons.Outlined.Bolt
    STAR -> Icons.Outlined.StarOutline
    LEAF -> Icons.Outlined.Eco
    DOG -> Icons.Outlined.Pets
    RABBIT -> Icons.Outlined.CrueltyFree
    FISH -> Icons.Outlined.SetMeal
    MOON -> Icons.Outlined.Bedtime
    SUN -> Icons.Outlined.WbSunny
    CLOUD -> Icons.Outlined.Cloud
    RAINBOW -> Icons.Outlined.Looks
    TREE -> Icons.Outlined.Park
    COFFEE -> Icons.Outlined.Coffee
    CROWN -> Icons.Outlined.EmojiEvents
    HEART -> Icons.Outlined.FavoriteBorder
    MUSIC -> Icons.Outlined.MusicNote
    HEADPHONES -> Icons.Outlined.Headphones
    DICE -> Icons.Outlined.Casino
    else -> Icons.Outlined.Monitor
}

/// The mark for a picture.
@Composable
fun pictureMark(p: ComputerPicture): Painter = drawn(p)?.let { painterResource(it) } ?: rememberVectorPainter(symbol(p))

@Composable
fun PictureIcon(p: ComputerPicture, size: Dp, tint: Color = Palette.soft, description: String? = null) =
    Icon(pictureMark(p), description, tint = tint, modifier = Modifier.size(size))

/// Every picture a computer can have, in one grid: computers, then the fun ones, as the core lists them; the one it
/// has ringed.
@Composable
fun PictureGrid(chosen: ComputerPicture, close: () -> Unit, pick: (ComputerPicture) -> Unit) {
    Popup(alignment = Alignment.BottomCenter, onDismissRequest = close, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
        Column(
            Modifier.padding(horizontal = 24.dp).clip(RoundedCornerShape(30.dp)).background(Palette.raised).padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            computerPictures().chunked(6).forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    row.forEach { c ->
                        Box(
                            Modifier.size(50.dp).clip(CircleShape).then(if (c.picture == chosen) Modifier.border(2.dp, Palette.signal, CircleShape) else Modifier)
                                .clickable { pick(c.picture) },
                            contentAlignment = Alignment.Center,
                        ) { PictureIcon(c.picture, 30.dp, Palette.ink, c.name) }
                    }
                }
            }
        }
    }
}
