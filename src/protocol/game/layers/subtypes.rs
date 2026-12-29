use super::*;

// Vocabulary membership, CR 205.3g–q. Spell types and creature types each
// belong to two card types; losing just one need not remove such a subtype.
fn groups() -> &'static [(Kind, &'static str)] {
    const GROUPS: &[(Kind, &str)] = &[
        (Kind::Artifact, "Attraction Blood Bobblehead Book Clue Communicator Contraption Equipment Food Fortification Gold Heartwood Incubator Infinity Junk Lander Map Mutagen Powerstone Spacecraft Stone Treasure Vehicle Vibranium"),
        (Kind::Enchantment, "Aura Background Cartouche Case Class Curse Plan Role Room Rune Saga Shard Shrine"),
        (Kind::Land, "Cave Desert Forest Gate Island Lair Locus Mine Mountain Plains Planet Power-Plant Sphere Swamp Tower Town Urza’s"),
        (Kind::Planeswalker, "Ajani Aminatou Angrath Arlinn Arzakon Ashiok Bahamut Basri Bolas Calix Chandra Comet Dack Dakkon Daretti Davriel Dellian Dihada Domri Dovin Dyfed Ellywick Elminster Elspeth Estrid Feroz Freyalise Garruk Gideon Greensleeves Grist Guff Huatli Jace Jared Jaya Jeska Kaito Karn Kasmina Kaya Kiora Koth Liliana Lolth Lukka Minsc Mordenkainen Nahiri Narset Niko Nissa Nixilis Oko Quintorius Ral Rowan Saheeli Samut Sarkhan Serra Sifa Sivitri Sorin Szat Tamiyo Tasha Teferi Teyo Tezzeret Thomil Tibalt Tyvar Ugin Urza Venser Vivien Vraska Vronos Will Windgrace Worzel Wrenn Xenagos Yanggu Yanling Zariel"),
        (Kind::Instant, "Adventure Arcane Lesson Omen Trap"),
        (Kind::Battle, "Siege"),
        (Kind::Creature, concat!(
            "Advisor Aenar Aetherborn Alien Ally Andorian Android Angel Antelope Ape Archer Archon Armadillo Army Artificer Assassin Assembly-Worker Astartes Atog Aurochs Avatar Azra ",
            "Badger Bajoran Balloon Barbarian Bard Basilisk Bat Bear Beast Beaver Beeble Beholder Berserker Betazoid Bird Bison Blinkmoth Boar Bolian Borg Brikar Bringer Brushwagg ",
            "Caitian Camarid Camel Capybara Cardassian Caribou Carrier Cat Centaur Child Chimera Citizen Cleric Clown Cockatrice Construct Coward Coyote Crab Crocodile C’tan Custodes Cyberman Cyclops ",
            "Dalek Dauthi Demigod Demon Denobulan Deserter Detective Devil Dinosaur Djinn Doctor Dog Dragon Drake Dreadnought Drix Drone Druid Dryad Dwarf ",
            "Echidna Edosian Efreet Egg El-Aurian Elder Eldrazi Elemental Elephant Elf Elk Employee Eternal Excalbian Eye Faerie Ferengi Ferret Fish Flagbearer Fox Fractal Frog Fungus ",
            "Gamer Gamma Gargoyle Germ Giant Giraffe Gith Glimmer Gnoll Gnome Goat Goblin God Golem Gorgon Gorn Graveborn Gremlin Griffin Guest ",
            "Hag Halfling Hamster Harpy Hedgehog Hellion Hero Hippo Hippogriff Hirogen Homarid Homunculus Horror Horse Human Hydra Hyena ",
            "Illusion Illyrian Imp Incarnation Inhuman Inkling Inquisitor Insect Jackal Jellyfish Jem’Hadar Juggernaut Kangaroo Kavu Kelpien Kirin Kithkin Klingon Knight Kobold Kor Kraken Kree Kwejian ",
            "Llama Lamia Lammasu Lanthanite Leech Lemur Leviathan Lhurgoyf Licid Lizard Lobster Manticore Masticore Medusan Melkotian Mercenary Merfolk Metathran Minion Minotaur Mite Mole Monger Mongoose Monk Monkey Moogle Moonfolk Mount Mouse Mutant Myr Mystic ",
            "Na’kuhl Nautilus Necron Nephilim Nightmare Nightstalker Ninja Noble Noggle Nomad Nymph Ocampa Octopus Officer Ogre Ooze Orb Orc Orgg Orion Otter Ouphe Ox Oyster ",
            "Pangolin Peasant Pegasus Pentavite Performer Pest Phelddagrif Phoenix Phyrexian Pilot Pincher Pirate Plant Platypus Porcupine Possum Praetor Primarch Prism Processor ",
            "Q Qu Rabbit Raccoon Ranger Rat Rebel Reflection Rhino Rigger Robot Rogue Romulan Sable Salamander Samurai Sand Saproling Satyr Scarecrow Scientist Scion Scorpion Scout Sculpture Seal Serf Serpent Servo Shade Shaman Shapeshifter Shark Sheep Shi’ar Siren Skeleton Skrull Skunk Slith Sliver Sloth Slug Snail Snake Soldier Soltari Sorcerer Spawn Specter Spellshaper Sphinx Spider Spike Spirit Splinter Sponge Spy Squid Squirrel Starfish Surrakar Survivor Symbiote Synth ",
            "Talaxian Talosian Tamarian Tellarite Tentacle Tetravite Thalakos Tholian Thopter Thrull Tiefling Tosk Toy Treefolk Tribble Trill Trilobite Triskelavite Troll Turtle Tyranid ",
            "Unicorn Utrom Vampire Varmint Vau-N’Akat Vedalken Villain Volver Vorta Vulcan Wall Walrus Warlock Warrior Weasel Weird Werewolf Whale Wizard Wolf Wolverine Wombat Worm Wraith Wurm Xindi Yeti Zombie Zubera"
        )),
    ];
    GROUPS
}

pub(super) fn creatures() -> impl Iterator<Item = &'static str> {
    groups()
        .iter()
        .filter(|(kind, _)| *kind == Kind::Creature)
        .flat_map(|(_, names)| names.split_ascii_whitespace())
        .chain(std::iter::once("Time Lord"))
}

pub(super) fn category(name: &str) -> Result<Kind> {
    if name.eq_ignore_ascii_case("Time Lord") {
        return Ok(Kind::Creature);
    }
    groups()
        .iter()
        .find(|(_, list)| {
            list.split_ascii_whitespace()
                .any(|s| s.eq_ignore_ascii_case(name))
        })
        .map(|(kind, _)| *kind)
        .ok_or_else(|| unsupported("205.3", "unknownSubtype"))
}

pub(super) fn can_have(types: &[Kind], name: &str) -> Result<bool> {
    let family = category(name)?;
    Ok(types.contains(&family)
        || (family == Kind::Creature && types.contains(&Kind::Kindred))
        || (family == Kind::Instant && types.contains(&Kind::Sorcery)))
}

pub(super) fn intrinsic_mana(face: &mut Face) -> Result<()> {
    if face.types.contains(&Kind::Land) {
        for (subtype, lane) in [
            ("Plains", 0),
            ("Island", 1),
            ("Swamp", 2),
            ("Mountain", 3),
            ("Forest", 4),
        ] {
            if face
                .subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(subtype))
            {
                if face.mana_lane.is_some_and(|l| l != lane) {
                    return Err(unsupported("305.6", "multipleManaLanes"));
                }
                face.mana_lane = Some(lane);
            }
        }
    }
    Ok(())
}
