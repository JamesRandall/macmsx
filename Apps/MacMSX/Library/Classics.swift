import Foundation

/// MacMSX's Top 25: what to look out in the loft. It's a guide, not a
/// shop: each lights up when your own copy of it is in the library.
struct Classic: Identifiable, Hashable {
    let rank: Int
    let title: String
    let year: Int
    let publisher: String
    let genre: String
    let blurb: String
    let hue: Double
    var id: Int { rank }

    static func matching(title: String) -> Classic? {
        let plain = { (s: String) in s.lowercased().replacingOccurrences(of: #"\((side|disc|disk|tape|part).*"#, with: "", options: .regularExpression).replacingOccurrences(of: "^the ", with: "", options: .regularExpression).filter { $0.isLetter || $0.isNumber || $0 == "+" } }
        let t = plain(title)
        return all.first { plain($0.title) == t }
    }

    static let all: [Classic] = [
        .init(rank: 1, title: "Metal Gear 2: Solid Snake", year: 1990, publisher: "Konami", genre: "Stealth", blurb: "The one that stayed at home. Radar, crawling, guards who hear you, and a plot with a doublecross in it, eight years before anybody else’s machine had the like.", hue: 0.33),
        .init(rank: 2, title: "Vampire Killer", year: 1986, publisher: "Konami", genre: "Platform", blurb: "Castlevania’s other half: the same whip and the same castle, but with keys to find, a shop or two, and no hurry to leave a room.", hue: 0.78),
        .init(rank: 3, title: "Space Manbow", year: 1989, publisher: "Konami", genre: "Shoot ’em up", blurb: "The machine was never meant to scroll like this. A fish-shaped ship, enormous machinery, and Konami’s sound chip in full voice.", hue: 0.55),
        .init(rank: 4, title: "The Maze of Galious", year: 1987, publisher: "Konami", genre: "Adventure", blurb: "Popolon and Aphrodite take turns in a huge castle full of secrets. People were still finding rooms years later.", hue: 0.1),
        .init(rank: 5, title: "Nemesis 2", year: 1987, publisher: "Konami", genre: "Shoot ’em up", blurb: "Bigger ships, stolen weapons and a story, with the first of the cartridges that brought five more voices of their own.", hue: 0.62),
        .init(rank: 6, title: "Knightmare", year: 1986, publisher: "Konami", genre: "Shoot ’em up", blurb: "Popolon marches up the screen to rescue Aphrodite, shooting question marks to see what they are. Short, hard and perfect.", hue: 0.03),
        .init(rank: 7, title: "Metal Gear", year: 1987, publisher: "Konami", genre: "Stealth", blurb: "Hideo Kojima couldn’t have many soldiers on the screen at once, so he made a game about not being seen by them.", hue: 0.28),
        .init(rank: 8, title: "Penguin Adventure", year: 1986, publisher: "Konami", genre: "Racing", blurb: "Twenty-four stages of ice, fish, holes and seals to bring home a golden apple. How often you pause matters more than you’d think.", hue: 0.52),
        .init(rank: 9, title: "Aleste", year: 1988, publisher: "Compile", genre: "Shoot ’em up", blurb: "Eight weapons, relentless speed and a rousing soundtrack. Compile did this better than anyone.", hue: 0.0),
        .init(rank: 10, title: "SD Snatcher", year: 1990, publisher: "Konami", genre: "Role-playing", blurb: "A cyberpunk thriller with very large heads. You choose which part of a robot to shoot, and its Sound Cartridge sings.", hue: 0.7),
        .init(rank: 11, title: "King’s Valley II", year: 1988, publisher: "Konami", genre: "Puzzle", blurb: "Vick digs for soul stones in sixty pyramids, and when they’re done there’s an editor to build your own.", hue: 0.13),
        .init(rank: 12, title: "Zanac", year: 1986, publisher: "Compile", genre: "Shoot ’em up", blurb: "It watches how you play and makes itself harder to suit. Be careful how good you are.", hue: 0.95),
        .init(rank: 13, title: "Salamander", year: 1987, publisher: "Konami", genre: "Shoot ’em up", blurb: "Two players, a few extra stages that the arcade never had, and a last one only seen with Nemesis 2 in the other slot.", hue: 0.05),
        .init(rank: 14, title: "Ys", year: 1987, publisher: "Falcom", genre: "Role-playing", blurb: "Adol walks into monsters, sword first. A small and gentle quest with music that’s never been out of print since.", hue: 0.6),
        .init(rank: 15, title: "Undeadline", year: 1989, publisher: "T&E Soft", genre: "Shoot ’em up", blurb: "A fighter, a witch or a ninja against a graveyard’s worth of horrors, in whatever order you like. All of them are hard.", hue: 0.83),
        .init(rank: 16, title: "The Treasure of Usas", year: 1987, publisher: "Konami", genre: "Platform", blurb: "Wit’s quick with a gun and Cles is quick with his feet, and what mood they’re in changes how they fight.", hue: 0.09),
        .init(rank: 17, title: "Puyo Puyo", year: 1991, publisher: "Compile", genre: "Puzzle", blurb: "Where the falling blobs began. Match four, start a chain, and bury somebody.", hue: 0.4),
        .init(rank: 18, title: "F1 Spirit", year: 1987, publisher: "Konami", genre: "Racing", blurb: "Start in small cars and work up to Formula 1. Build your own from parts, and mind the fuel.", hue: 0.98),
        .init(rank: 19, title: "Xak", year: 1989, publisher: "MicroCabin", genre: "Role-playing", blurb: "Latok sets out after a demon with one arm. Lovely drawing, and a machine-load of dialogue.", hue: 0.45),
        .init(rank: 20, title: "Laydock", year: 1986, publisher: "T&E Soft", genre: "Shoot ’em up", blurb: "Two ships that can join into one, scrolling smoothly up an MSX2 when hardly anything did.", hue: 0.58),
        .init(rank: 21, title: "Psycho World", year: 1988, publisher: "Hertz", genre: "Platform", blurb: "Lucia’s psychic powers freeze water, burn ice and float across gaps, and the whole screen glides along with her.", hue: 0.88),
        .init(rank: 22, title: "La Abadía del Crimen", year: 1988, publisher: "Opera Soft", genre: "Adventure", blurb: "A medieval murder in an abbey that keeps its own hours. Be late for prayers and the abbot will have something to say.", hue: 0.07),
        .init(rank: 23, title: "Eggerland Mystery", year: 1985, publisher: "HAL Laboratory", genre: "Puzzle", blurb: "Lolo’s first outing: hearts to collect, blocks to push, and a long hard look at the screen before you touch anything.", hue: 0.2),
        .init(rank: 24, title: "Antarctic Adventure", year: 1984, publisher: "Konami", genre: "Racing", blurb: "A penguin runs round the bottom of the world from base to base, against the clock. A great many people’s first game.", hue: 0.5),
        .init(rank: 25, title: "Road Fighter", year: 1985, publisher: "Konami", genre: "Racing", blurb: "Overtake everything, hit nothing, and don’t skid. It takes a minute to learn.", hue: 0.3),
    ]
}
