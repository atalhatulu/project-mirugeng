    use super::*;

    #[test]
    fn test_flora_atlas_species_layout_for_10_trees() {
        assert_eq!(TREE_KIND_COUNT, 10);
        assert_eq!(TREE_ATLAS_SLOTS, 30);
        assert_eq!(SPECIES_PROP_BASE, 45);
        assert_eq!(PROP_SPECIES_COUNT, 14);
        assert_eq!(SPECIES_OBJ_BASE, 59);
        assert_eq!(SPECIES_CAMPFIRE, 59);
        assert_eq!(SPECIES_CREATURE_BASE, 60);
        assert_eq!(SPECIES_VM_BASE, 62);
        assert_eq!(SPECIES_DROP_BASE, 63);
        assert_eq!(DROP_SPECIES_COUNT, 6);
        assert_eq!(VM_SPECIES_COUNT, 7);
        assert_eq!(FLORA_SPECIES_COUNT, 69);
    }

    #[test]
    fn test_flora_atlas_builds_active_species() {
        let (_verts, _idxs, ranges) = build_flora_mesh_atlas();
        for sp in [
            SPECIES_GRASS,
            SPECIES_FLOWER,
            SPECIES_BUSH,
            SPECIES_PINE,
            SPECIES_OAK,
            SPECIES_BOULDER,
            SPECIES_DISTANT_TREE,
            SPECIES_DISTANT_PINE,
            SPECIES_PROP_CACTUS_BASE,
            SPECIES_PROP_ROCK_BASE,
            SPECIES_PROP_MUSHROOM_BASE,
            SPECIES_PROP_LOG_BASE,
            SPECIES_CAMPFIRE,
            SPECIES_PARTICLE_CUBE,
            SPECIES_DROP_LOG,
            SPECIES_DROP_STONE,
            SPECIES_DROP_TOOL,
            SPECIES_DROP_FOOD,
            SPECIES_DROP_TORCH,
            SPECIES_DROP_BLOCK,
        ] {
            assert!(
                ranges[sp].index_count > 0,
                "tur {sp} icin gecerli mesh uretilmeli"
            );
        }
    }
