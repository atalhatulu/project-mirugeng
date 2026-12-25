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
        assert_eq!(DROP_SPECIES_COUNT, 10);
        assert_eq!(VM_SPECIES_COUNT, 11);
        assert_eq!(SPECIES_ANIMAL_BASE, 73);
        assert_eq!(ANIMAL_SPECIES_COUNT, 5);
        assert_eq!(SPECIES_PROJECTILE_BASE, 78);
        assert_eq!(SPECIES_PROJECTILE_ARROW, 78);
        assert_eq!(PROJECTILE_SPECIES_COUNT, 1);
        assert_eq!(SPECIES_HOSTILE_BASE, 79);
        assert_eq!(SPECIES_ANIMAL_WOLF, 79);
        assert_eq!(SPECIES_ANIMAL_GOLEM, 80);
        assert_eq!(HOSTILE_SPECIES_COUNT, 2);
        assert_eq!(SPECIES_CROP_BASE, 81);
        assert_eq!(SPECIES_CROP_STAGE0, 81);
        assert_eq!(SPECIES_CROP_STAGE1, 82);
        assert_eq!(SPECIES_CROP_STAGE2, 83);
        assert_eq!(CROP_SPECIES_COUNT, 3);
        assert_eq!(SPECIES_CAVE_HOSTILE_BASE, 84);
        assert_eq!(SPECIES_ANIMAL_CAVE_CRAWLER, 84);
        assert_eq!(SPECIES_ANIMAL_CRYSTAL_GOLEM, 85);
        assert_eq!(CAVE_HOSTILE_SPECIES_COUNT, 2);
        assert_eq!(FLORA_SPECIES_COUNT, 86);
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
            SPECIES_DROP_PICKAXE,
            SPECIES_DROP_SWORD,
            SPECIES_DROP_SHOVEL,
            SPECIES_DROP_MEAT,
            SPECIES_ANIMAL_RABBIT,
            SPECIES_ANIMAL_DEER,
            SPECIES_ANIMAL_FISH,
            SPECIES_ANIMAL_SHEEP,
            SPECIES_ANIMAL_COW,
            SPECIES_PROJECTILE_ARROW,
            SPECIES_ANIMAL_WOLF,
            SPECIES_ANIMAL_GOLEM,
            SPECIES_CROP_STAGE0,
            SPECIES_CROP_STAGE1,
            SPECIES_CROP_STAGE2,
            SPECIES_ANIMAL_CAVE_CRAWLER,
            SPECIES_ANIMAL_CRYSTAL_GOLEM,
        ] {
            assert!(
                ranges[sp].index_count > 0,
                "tur {sp} icin gecerli mesh uretilmeli"
            );
        }
    }

    #[test]
    fn test_all_plants_and_flowers_align_to_6_25cm_grid_or_half_ratio() {
        let (verts, idxs, ranges) = build_flora_mesh_atlas();
        let assert_grid = |sp: usize, unit_m: f32| {
            let rng = ranges[sp];
            assert!(rng.index_count > 0, "tur {sp} bos olmamali");
            for k in 0..rng.index_count {
                let idx = idxs[(rng.index_offset + k) as usize] as i32 + rng.vertex_offset;
                let p = verts[idx as usize].pos_wind;
                for axis in 0..3 {
                    let q = p[axis] / unit_m;
                    assert!(
                        (q - q.round()).abs() < 1e-3,
                        "tur {sp} eksen {axis} degeri {} {unit_m} izgarasina oturmuyor (q={q})",
                        p[axis]
                    );
                }
            }
        };
        // TÜM aktif bitkiler, otlar, eğreltiler, sazlıklar, çiçekler, laleler, nilüfer, yosun ve mercan birebir 6.25 cm (0.0625 m)!
        for sp in [
            SPECIES_GRASS,
            SPECIES_FLOWER,
            SPECIES_BUSH,
            SPECIES_PINE,
            SPECIES_OAK,
            SPECIES_BOULDER,
            SPECIES_KELP,
            SPECIES_CORAL,
            SPECIES_TULIP_CLUSTER,
            SPECIES_LILYPAD,
            SPECIES_ANIMAL_WOLF,
            SPECIES_ANIMAL_GOLEM,
            SPECIES_CROP_STAGE0,
            SPECIES_CROP_STAGE1,
            SPECIES_CROP_STAGE2,
            SPECIES_ANIMAL_CAVE_CRAWLER,
            SPECIES_ANIMAL_CRYSTAL_GOLEM,
        ] {
            assert_grid(sp, 0.0625);
        }
    }
