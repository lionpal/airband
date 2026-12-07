import SwiftUI

/// A mark drawn like a letter: one of the system's symbols, or one of the app's own in its asset catalogue
/// (Resources/Assets.xcassets, the `.symbolset`s), which takes the font's size and weight the same way.
enum Glyph: Hashable, Sendable {
    case sf(String)
    case asset(String)

    var image: Image {
        switch self {
        case .sf(let name): Image(systemName: name)
        case .asset(let name): Image(name)
        }
    }
    #if os(iOS)
    /// For UIKit's screens (the car's).
    var uiImage: UIImage? {
        switch self {
        case .sf(let name): UIImage(systemName: name)
        case .asset(let name): UIImage(named: name)
        }
    }
    #endif
}

extension Label where Title == Text, Icon == Image {
    init(_ title: String, glyph: Glyph) {
        self.init { Text(title) } icon: { glyph.image }
    }
}

/// His computers as the screens show them: the picture of each, and which is his main one.
extension RadioModel {
    /// The pictures a computer can have, with their names, in the order the picker shows them: computers, then
    /// fun ones, as the core lists them.
    nonisolated static var pictures: [PictureChoice] { computerPictures() }

    /// The mark for a picture, as the core gives it.
    nonisolated static func glyph(_ picture: ComputerPicture) -> Glyph {
        switch picture {
        case .laptop: .sf("laptopcomputer")
        case .mini: .sf("macmini")
        case .studio: .sf("macstudio")
        case .imac: .sf("desktopcomputer")
        case .pro: .sf("macpro.gen3")
        case .plain: .sf("display")
        case .pc: .sf("pc")
        case .server: .sf("server.rack")
        case .chip: .sf("cpu")
        case .tower: .asset("computer.tower")
        case .cat: .asset("face.cat")
        case .alien: .asset("face.alien")
        case .paw: .sf("pawprint")
        case .game: .sf("gamecontroller")
        case .flame: .sf("flame")
        case .bolt: .sf("bolt")
        case .star: .sf("star")
        case .leaf: .sf("leaf")
        case .dog: .sf("dog")
        case .fox: .asset("face.fox")
        case .rabbit: .sf("hare")
        case .panda: .asset("face.panda")
        case .owl: .asset("face.owl")
        case .frog: .asset("face.frog")
        case .fish: .sf("fish")
        case .octopus: .asset("octopus")
        case .ghost: .asset("face.ghost")
        case .robot: .asset("face.robot")
        case .skull: .asset("face.skull")
        case .smiley: .asset("face.smiley")
        case .rocket: .asset("rocket")
        case .ufo: .asset("ufo")
        case .planet: .asset("planet")
        case .moon: .sf("moon")
        case .sun: .sf("sun.max")
        case .cloud: .sf("cloud")
        case .rainbow: .sf("rainbow")
        case .tree: .sf("tree")
        case .flower: .asset("flower")
        case .mushroom: .asset("mushroom")
        case .cactus: .asset("cactus")
        // SF has a slice from 27 on; before that, the app's own
        case .pizza: if #available(iOS 27, macOS 27, *) { .sf("pizza.slice") } else { .asset("pizza") }
        case .coffee: .sf("cup.and.saucer")
        case .donut: .asset("donut")
        case .crown: .sf("crown")
        case .gem: .asset("gem")
        case .heart: .sf("heart")
        case .music: .sf("music.note")
        case .headphones: .sf("headphones")
        case .dice: .sf("dice")
        case .anchor: .asset("anchor")
        }
    }
    /// The mark for a computer, by its id.
    func icon(of computer: String) -> Glyph { Self.glyph(view.stations.first { $0.id == computer }?.picture ?? .plain) }
    /// What the default computer is for, in the words used wherever he chooses it.
    nonisolated static let mainComputerNote = "New agents start here."
    func setMainComputer(_ computer: String) {
        guard !computer.isEmpty else { return }
        desk.setMainComputer(computer: computer)
    }
    func setPicture(_ picture: ComputerPicture, of computer: String) {
        desk.setComputerPicture(computer: computer, picture: picture)
    }
}
