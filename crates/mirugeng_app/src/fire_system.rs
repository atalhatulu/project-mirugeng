//! Bounded, deterministic flora fire physics (campfire / fire arrow ignition,
//! capped spread radius, rain extinguishing, and charcoal/coal burnout drops).

use glam::Vec3;
use mirugeng_render::flora::{
    FloraInstance, SPECIES_BUSH, SPECIES_FLOWER, SPECIES_GRASS, SPECIES_OAK, SPECIES_PINE,
    SPECIES_PROP_BASE, SPECIES_PROP_LOG_BASE, SPECIES_TREE_BASE, SPECIES_TULIP_CLUSTER,
};

pub const MAX_BURNING_NODES: usize = 64;
pub const MAX_SPREAD_RADIUS_M: f32 = 28.0;
pub const CAMPFIRE_IGNITE_RADIUS_M: f32 = 4.2;
pub const FIRE_ARROW_IGNITE_RADIUS_M: f32 = 3.2;
pub const TREE_SPREAD_RADIUS_M: f32 = 7.5;

#[inline]
pub fn is_tree_species(sp: usize) -> bool {
    (SPECIES_TREE_BASE..SPECIES_PROP_BASE).contains(&sp)
        || sp == SPECIES_OAK
        || sp == SPECIES_PINE
}

#[inline]
pub fn is_flammable_species(sp: usize) -> bool {
    is_tree_species(sp)
        || sp == SPECIES_BUSH
        || sp == SPECIES_GRASS
        || sp == SPECIES_FLOWER
        || sp == SPECIES_TULIP_CLUSTER
        || (SPECIES_PROP_LOG_BASE..SPECIES_PROP_BASE + 14).contains(&sp)
}

#[derive(Clone, Debug)]
pub struct BurningFlora {
    pub species: usize,
    pub pos_scale: [f32; 4],
    pub origin_pos: Vec3,
    pub burn_t: f32,
    pub duration_s: f32,
    pub spread_cd: f32,
    pub fx_cd: f32,
}

#[derive(Clone, Debug)]
pub struct BurntOutEvent {
    pub species: usize,
    pub pos_scale: [f32; 4],
    pub is_tree: bool,
}

#[derive(Default, Debug)]
pub struct FireTickOutput {
    pub fx_positions: Vec<Vec3>,
    pub burnt_out: Vec<BurntOutEvent>,
}

#[derive(Default)]
pub struct FireSystem {
    nodes: Vec<BurningFlora>,
    campfire_scan_cd: f32,
}

impl FireSystem {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            campfire_scan_cd: 0.0,
        }
    }

    #[cfg(test)]
    pub fn active_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_burning_at(&self, pos: Vec3) -> bool {
        self.nodes.iter().any(|n| {
            let p = Vec3::new(n.pos_scale[0], n.pos_scale[1], n.pos_scale[2]);
            (p - pos).length_squared() < 0.35 * 0.35
        })
    }

    pub fn ignite_near(
        &mut self,
        center: Vec3,
        radius: f32,
        origin: Vec3,
        flora_lists: &[Vec<FloraInstance>],
        max_new: usize,
    ) -> usize {
        if max_new == 0 || self.nodes.len() >= MAX_BURNING_NODES || radius <= 0.0 {
            return 0;
        }
        let r2 = radius * radius;
        let max_r2 = MAX_SPREAD_RADIUS_M * MAX_SPREAD_RADIUS_M;
        let mut ignited = 0usize;
        for (sp, list) in flora_lists.iter().enumerate() {
            if !is_flammable_species(sp) {
                continue;
            }
            for inst in list {
                if self.nodes.len() >= MAX_BURNING_NODES || ignited >= max_new {
                    return ignited;
                }
                let p = Vec3::new(inst.pos_scale[0], inst.pos_scale[1], inst.pos_scale[2]);
                if (p - center).length_squared() > r2 {
                    continue;
                }
                if (p - origin).length_squared() > max_r2 {
                    continue;
                }
                if self.is_burning_at(p) {
                    continue;
                }
                let duration_s = if is_tree_species(sp) { 10.0 } else { 4.5 };
                self.nodes.push(BurningFlora {
                    species: sp,
                    pos_scale: inst.pos_scale,
                    origin_pos: origin,
                    burn_t: 0.0,
                    duration_s,
                    spread_cd: 1.6,
                    fx_cd: 0.0,
                });
                ignited += 1;
            }
        }
        ignited
    }

    pub fn update(
        &mut self,
        dt: f32,
        rain_intensity: f32,
        campfire_positions: &[Vec3],
        flora_lists: &[Vec<FloraInstance>],
    ) -> FireTickOutput {
        let mut out = FireTickOutput::default();
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return out;
        }
        let raining = rain_intensity > 0.35;
        if !raining && !campfire_positions.is_empty() {
            self.campfire_scan_cd -= dt;
            if self.campfire_scan_cd <= 0.0 {
                self.campfire_scan_cd = 0.65;
                for &cp in campfire_positions {
                    self.ignite_near(cp, CAMPFIRE_IGNITE_RADIUS_M, cp, flora_lists, 2);
                }
            }
        }

        let mut spread_requests: Vec<(Vec3, Vec3)> = Vec::new();
        let mut i = 0usize;
        while i < self.nodes.len() {
            let n = &mut self.nodes[i];
            let p = Vec3::new(n.pos_scale[0], n.pos_scale[1], n.pos_scale[2]);
            let is_tree = is_tree_species(n.species);
            if raining {
                n.burn_t += dt * 3.0;
                if n.burn_t >= n.duration_s {
                    // Rain extinguishes the fire without destroying the tree/plant.
                    self.nodes.swap_remove(i);
                    continue;
                }
                i += 1;
                continue;
            }

            n.burn_t += dt;
            n.spread_cd -= dt;
            n.fx_cd -= dt;
            if n.fx_cd <= 0.0 {
                n.fx_cd = 0.18;
                if is_tree {
                    let scale = n.pos_scale[3].max(0.6);
                    out.fx_positions.push(p + Vec3::Y * 2.2);
                    out.fx_positions
                        .push(p + Vec3::Y * (scale * 3.8).clamp(2.5, 6.5));
                } else {
                    out.fx_positions.push(p + Vec3::Y * 0.45);
                }
            }
            if n.burn_t > 1.2 && n.spread_cd <= 0.0 {
                n.spread_cd = 1.6;
                spread_requests.push((p, n.origin_pos));
            }
            if n.burn_t >= n.duration_s {
                let ev = BurntOutEvent {
                    species: n.species,
                    pos_scale: n.pos_scale,
                    is_tree,
                };
                self.nodes.swap_remove(i);
                out.burnt_out.push(ev);
                continue;
            }
            i += 1;
        }

        for (src, origin) in spread_requests {
            self.ignite_near(src, TREE_SPREAD_RADIUS_M, origin, flora_lists, 1);
        }
        out
    }

    pub fn light_positions(&self, max_lights: usize) -> Vec<Vec3> {
        self.nodes
            .iter()
            .take(max_lights)
            .map(|n| Vec3::new(n.pos_scale[0], n.pos_scale[1] + 1.8, n.pos_scale[2]))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirugeng_render::flora::FLORA_SPECIES_COUNT;

    fn empty_lists() -> Vec<Vec<FloraInstance>> {
        vec![Vec::new(); FLORA_SPECIES_COUNT]
    }

    #[test]
    fn test_campfire_and_arrow_ignite_flammable_flora_and_cap_nodes() {
        let mut lists = empty_lists();
        for i in 0..(MAX_BURNING_NODES + 20) {
            lists[SPECIES_TREE_BASE].push(FloraInstance {
                pos_scale: [i as f32 * 0.4, 64.0, 0.0, 1.0],
                rot_color: [0.0, 1.0, 1.0, 1.0],
            });
        }
        let mut sys = FireSystem::new();
        let added = sys.ignite_near(
            Vec3::new(0.0, 64.0, 0.0),
            MAX_SPREAD_RADIUS_M,
            Vec3::new(0.0, 64.0, 0.0),
            &lists,
            MAX_BURNING_NODES + 10,
        );
        assert_eq!(added, MAX_BURNING_NODES);
        assert_eq!(sys.active_count(), MAX_BURNING_NODES);
    }

    #[test]
    fn test_fire_spread_respects_max_radius_and_rain_extinguishes() {
        let mut lists = empty_lists();
        lists[SPECIES_TREE_BASE].push(FloraInstance {
            pos_scale: [0.0, 64.0, 0.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        lists[SPECIES_TREE_BASE].push(FloraInstance {
            pos_scale: [MAX_SPREAD_RADIUS_M + 10.0, 64.0, 0.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        let mut sys = FireSystem::new();
        assert_eq!(
            sys.ignite_near(Vec3::new(0.0, 64.0, 0.0), 50.0, Vec3::new(0.0, 64.0, 0.0), &lists, 5),
            1
        );
        let mut last = FireTickOutput::default();
        for _ in 0..45 {
            last = sys.update(0.1, 0.85, &[], &lists);
        }
        assert_eq!(sys.active_count(), 0);
        assert!(last.burnt_out.is_empty());
    }

    #[test]
    fn test_burnout_emits_removal_event_for_tree() {
        let mut lists = empty_lists();
        lists[SPECIES_TREE_BASE].push(FloraInstance {
            pos_scale: [2.0, 64.0, 0.0, 1.0],
            rot_color: [0.0, 1.0, 1.0, 1.0],
        });
        let mut sys = FireSystem::new();
        let cp = Vec3::new(0.0, 64.0, 0.0);
        let mut total_burnt = 0usize;
        for _ in 0..115 {
            let out = sys.update(0.1, 0.0, &[cp], &lists);
            total_burnt += out.burnt_out.len();
        }
        assert_eq!(total_burnt, 1);
    }
}
