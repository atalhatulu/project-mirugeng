//! Ballistic arrow projectiles for Bow & Arrow hunting.
//!
//! Pure simulation module with zero GPU dependencies: gravity + linear drag,
//! sub-stepped segment collision against `WildlifeSystem` and solid terrain,
//! stuck/collectible arrows, and flora atlas instancing (`SPECIES_PROJECTILE_ARROW`).

use glam::Vec3;
use mirugeng_render::flora::{FloraInstance, SPECIES_PROJECTILE_ARROW};

use crate::wildlife::WildlifeSystem;

pub const BOW_MAX_DRAW_SECS: f32 = 1.1;
pub const ARROW_GRAVITY: f32 = 18.0;
pub const ARROW_DRAG: f32 = 0.35;
pub const ARROW_MIN_SPEED: f32 = 14.0;
pub const ARROW_MAX_SPEED: f32 = 42.0;
pub const ARROW_MAX_COUNT: usize = 64;
pub const ARROW_MAX_AGE_SECS: f32 = 60.0;
pub const ARROW_PICKUP_MIN_AGE_SECS: f32 = 0.35;

#[derive(Clone, Copy, Debug)]
pub struct ArrowProjectile {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub damage: u8,
    pub stuck: bool,
    pub age: f32,
}

#[derive(Default)]
pub struct ProjectileSystem {
    pub arrows: Vec<ArrowProjectile>,
}

impl ProjectileSystem {
    pub fn new() -> Self {
        Self {
            arrows: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.arrows.clear();
    }

    /// Yaw matching `shaders/flora.vert` Y-rotation of local `+Z`:
    /// `(x*cos - z*sin, y, x*sin + z*cos)` maps `(0, 0, 1)` to `(-sin(yaw), 0, cos(yaw))`.
    #[inline]
    fn yaw_from_dir(dx: f32, dz: f32) -> f32 {
        (-dx).atan2(dz)
    }

    #[inline]
    fn pitch_from_vel(vel: Vec3) -> f32 {
        let horiz = (vel.x * vel.x + vel.z * vel.z).sqrt();
        vel.y.atan2(horiz.max(1e-5))
    }

    /// Spawns a new arrow projectile from `origin` along `dir` scaled by draw charge (`0.0..=1.0`).
    pub fn spawn_arrow(&mut self, origin: Vec3, dir: Vec3, charge_01: f32) -> &ArrowProjectile {
        let c = charge_01.clamp(0.0, 1.0);
        let fwd = dir.normalize_or_zero();
        let fwd = if fwd.length_squared() < 0.5 {
            Vec3::Z
        } else {
            fwd
        };
        let speed = ARROW_MIN_SPEED + (ARROW_MAX_SPEED - ARROW_MIN_SPEED) * c;
        let vel = fwd * speed;
        let damage = (1 + (c * 3.0).round() as u8).clamp(1, 4);
        let yaw = Self::yaw_from_dir(fwd.x, fwd.z);
        let pitch = Self::pitch_from_vel(vel);

        if self.arrows.len() >= ARROW_MAX_COUNT {
            // Evict oldest stuck arrow first, else oldest arrow overall.
            if let Some(pos) = self.arrows.iter().position(|a| a.stuck) {
                self.arrows.remove(pos);
            } else {
                self.arrows.remove(0);
            }
        }

        self.arrows.push(ArrowProjectile {
            pos: origin,
            vel,
            yaw,
            pitch,
            damage,
            stuck: false,
            age: 0.0,
        });
        self.arrows.last().expect("just pushed arrow")
    }

    /// Steps all active arrows with gravity, linear drag, sub-stepped wildlife hits,
    /// and solid terrain stick detection.
    pub fn update(
        &mut self,
        dt: f32,
        wildlife: &mut WildlifeSystem,
        is_solid: impl Fn(Vec3) -> bool,
        mut on_kill: impl FnMut(Vec3, &[(usize, u32)]),
    ) {
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return;
        }

        let mut i = 0usize;
        while i < self.arrows.len() {
            let mut remove = false;
            let arrow = &mut self.arrows[i];
            arrow.age += dt;
            if arrow.age >= ARROW_MAX_AGE_SECS {
                self.arrows.swap_remove(i);
                continue;
            }
            if arrow.stuck {
                i += 1;
                continue;
            }

            let steps = ((arrow.vel.length() * dt / 0.45).ceil() as usize).clamp(1, 6);
            let sub_dt = dt / steps as f32;
            let origin_pos = arrow.pos;

            for _ in 0..steps {
                let p0 = arrow.pos;
                // Gravity + linear drag
                arrow.vel.y -= ARROW_GRAVITY * sub_dt;
                let drag = (1.0 - ARROW_DRAG * sub_dt).clamp(0.0, 1.0);
                arrow.vel *= drag;
                let p1 = p0 + arrow.vel * sub_dt;

                // 1. Check wildlife hit first along [p0, p1].
                if let Some((ent_idx, _t)) = wildlife.segment_hit(p0, p1) {
                    if let Some((drop_pos, drops)) =
                        wildlife.damage_entity(ent_idx, arrow.damage, origin_pos)
                    {
                        on_kill(drop_pos, drops);
                    }
                    remove = true;
                    break;
                }

                // 2. Check solid terrain / block hit at p1.
                if is_solid(p1) {
                    arrow.pos = p0.lerp(p1, 0.65);
                    arrow.vel = Vec3::ZERO;
                    arrow.stuck = true;
                    break;
                }

                arrow.pos = p1;
                if arrow.vel.length_squared() > 0.01 {
                    arrow.yaw = Self::yaw_from_dir(arrow.vel.x, arrow.vel.z);
                    arrow.pitch = Self::pitch_from_vel(arrow.vel);
                }
            }

            if remove {
                self.arrows.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Collects up to `max_take` stuck arrows within `pickup_radius` of `player_pos`
    /// (after brief grace age). If `max_take == 0`, no arrows are removed.
    pub fn collect_near_with_limit(
        &mut self,
        player_pos: Vec3,
        pickup_radius: f32,
        max_take: u32,
    ) -> u32 {
        if max_take == 0 {
            return 0;
        }
        let r2 = pickup_radius * pickup_radius;
        let mut collected = 0u32;
        let mut i = 0usize;
        while i < self.arrows.len() && collected < max_take {
            let a = &self.arrows[i];
            if a.stuck
                && a.age >= ARROW_PICKUP_MIN_AGE_SECS
                && (a.pos - player_pos).length_squared() <= r2
            {
                self.arrows.swap_remove(i);
                collected += 1;
            } else {
                i += 1;
            }
        }
        collected
    }

    /// Collects stuck arrows within `pickup_radius` of `player_pos` (after brief grace age).
    /// Returns the number of arrows recovered for `ITEM_ARROW`.
    pub fn try_collect_near(&mut self, player_pos: Vec3, pickup_radius: f32) -> u32 {
        self.collect_near_with_limit(player_pos, pickup_radius, u32::MAX)
    }

    /// Appends GPU instances for all live/stuck arrows into `SPECIES_PROJECTILE_ARROW`.
    pub fn append_flora_instances(&self, flora_lists: &mut [Vec<FloraInstance>]) {
        let Some(list) = flora_lists.get_mut(SPECIES_PROJECTILE_ARROW) else {
            return;
        };
        for a in &self.arrows {
            list.push(FloraInstance {
                pos_scale: [a.pos.x, a.pos.y, a.pos.z, 1.0],
                rot_color: [a.yaw, 1.0, 1.0, 1.0],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wildlife::{WildlifeEntity, WildlifeKind};

    #[test]
    fn test_arrow_gravity_and_drag_arc() {
        let mut proj = ProjectileSystem::new();
        let mut wl = WildlifeSystem::new();
        proj.spawn_arrow(Vec3::new(0.0, 10.0, 0.0), Vec3::Z, 1.0);
        let init_speed = proj.arrows[0].vel.length();
        assert!((init_speed - ARROW_MAX_SPEED).abs() < 1e-3);

        for _ in 0..5 {
            proj.update(0.05, &mut wl, |_| false, |_, _| {});
        }
        let a = &proj.arrows[0];
        assert!(!a.stuck);
        assert!(a.pos.z > 5.0, "arrow should fly forward along +Z");
        assert!(a.pos.y < 10.0, "gravity should pull arrow downward");
        assert!(a.vel.y < 0.0);
        assert!(a.pitch < 0.0);
    }

    #[test]
    fn test_arrow_hits_and_kills_wildlife_with_loot() {
        let mut proj = ProjectileSystem::new();
        let mut wl = WildlifeSystem::new();
        wl.entities.push(WildlifeEntity {
            kind: WildlifeKind::Sheep,
            pos: Vec3::new(0.0, 10.0, 6.0),
            yaw: 0.0,
            hp: 3,
            fleeing: false,
            grazing: false,
            timer: 2.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
        });

        proj.spawn_arrow(Vec3::new(0.0, 10.56, 0.0), Vec3::Z, 1.0);
        let mut got_drops: Vec<(usize, u32)> = Vec::new();
        for _ in 0..10 {
            proj.update(0.04, &mut wl, |_| false, |_pos, drops| {
                got_drops.extend_from_slice(drops);
            });
        }
        assert!(wl.entities.is_empty(), "sheep should be killed by full-draw arrow");
        assert!(proj.arrows.is_empty(), "arrow removed after hitting entity");
        assert!(got_drops.contains(&(crate::catalog::ITEM_RAW_MEAT, 2)));
        assert!(got_drops.contains(&(crate::catalog::ITEM_WOOL, 2)));
    }

    #[test]
    fn test_arrow_sticks_in_terrain_and_is_collectible() {
        let mut proj = ProjectileSystem::new();
        let mut wl = WildlifeSystem::new();
        proj.spawn_arrow(Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, -0.5, 1.0), 0.5);

        for _ in 0..20 {
            proj.update(0.05, &mut wl, |p| p.y <= 3.0, |_, _| {});
        }
        assert_eq!(proj.arrows.len(), 1);
        assert!(proj.arrows[0].stuck, "arrow should stick in terrain");
        assert_eq!(proj.arrows[0].vel, Vec3::ZERO);

        let pos = proj.arrows[0].pos;
        let picked = proj.try_collect_near(pos, 2.0);
        assert_eq!(picked, 1);
        assert!(proj.arrows.is_empty());
    }

    #[test]
    fn test_arrow_pool_caps_at_max_count() {
        let mut proj = ProjectileSystem::new();
        for i in 0..(ARROW_MAX_COUNT + 5) {
            proj.spawn_arrow(Vec3::new(i as f32, 2.0, 0.0), Vec3::Z, 0.2);
        }
        assert_eq!(proj.arrows.len(), ARROW_MAX_COUNT);
    }
}
