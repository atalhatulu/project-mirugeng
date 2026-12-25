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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArrowKind {
    #[default]
    Normal,
    Fire,
    Crystal,
}

#[derive(Clone, Copy, Debug)]
pub struct ArrowProjectile {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub damage: u8,
    pub kind: ArrowKind,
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

    /// Yaw matching `shaders/flora.vert`'s `0x50000000` Euler pack Y-rotation of local `+Z`:
    /// `(x*cos + z*sin, y, -x*sin + z*cos)` maps `(0, 0, 1)` to `(sin(yaw), 0, cos(yaw))`.
    #[inline]
    fn yaw_from_dir(dx: f32, dz: f32) -> f32 {
        dx.atan2(dz)
    }

    #[inline]
    fn wrap_pi(angle: f32) -> f32 {
        let tau = std::f32::consts::TAU;
        let mut a = (angle + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
        if a < -std::f32::consts::PI {
            a += tau;
        }
        a
    }

    /// Packs `(yaw, pitch)` for a `+Z`-forward arrow into `shaders/flora.vert`'s
    /// `0x50000000 | yaw(10b) | tilt(10b) | roll(8b)` Euler format.
    pub fn pack_arrow_euler(yaw: f32, pitch: f32) -> f32 {
        let pi = std::f32::consts::PI;
        let (t_yaw, t_tilt, t_roll) = if pitch <= 0.0 {
            (Self::wrap_pi(yaw), (-pitch).clamp(0.0, pi), 0.0)
        } else {
            (Self::wrap_pi(yaw + pi), pitch.clamp(0.0, pi), pi)
        };
        let y_bits = (((t_yaw / pi) * 0.5 + 0.5).clamp(0.0, 1.0) * 1023.0).round() as u32;
        let t_bits = ((t_tilt / pi).clamp(0.0, 1.0) * 1023.0).round() as u32;
        let r_bits = (((t_roll / pi) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u32;
        let packed =
            0x5000_0000u32 | (y_bits & 1023) | ((t_bits & 1023) << 10) | ((r_bits & 255) << 20);
        f32::from_bits(packed)
    }

    #[inline]
    fn pitch_from_vel(vel: Vec3) -> f32 {
        let horiz = (vel.x * vel.x + vel.z * vel.z).sqrt();
        vel.y.atan2(horiz.max(1e-5))
    }

    /// Spawns a new normal arrow projectile from `origin` along `dir` scaled by draw charge (`0.0..=1.0`).
    #[cfg(test)]
    pub fn spawn_arrow(&mut self, origin: Vec3, dir: Vec3, charge_01: f32) -> &ArrowProjectile {
        self.spawn_arrow_kind(origin, dir, charge_01, ArrowKind::Normal)
    }

    /// Spawns a new arrow projectile of the given `kind` from `origin` along `dir` scaled by draw charge (`0.0..=1.0`).
    pub fn spawn_arrow_kind(
        &mut self,
        origin: Vec3,
        dir: Vec3,
        charge_01: f32,
        kind: ArrowKind,
    ) -> &ArrowProjectile {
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
            kind,
            stuck: false,
            age: 0.0,
        });
        self.arrows.last().expect("just pushed arrow")
    }

    /// Returns positions of up to 4 active/stuck `ArrowKind::Fire` arrows for dynamic lighting.
    pub fn fire_arrow_light_positions(&self) -> Vec<Vec3> {
        self.arrows
            .iter()
            .filter(|a| a.kind == ArrowKind::Fire)
            .take(4)
            .map(|a| a.pos)
            .collect()
    }

    /// Steps all active arrows with gravity, linear drag, sub-stepped wildlife hits,
    /// and solid terrain stick detection. Returns the number of wildlife hits this step.
    #[cfg(test)]
    pub fn update(
        &mut self,
        dt: f32,
        wildlife: &mut WildlifeSystem,
        is_solid: impl Fn(Vec3) -> bool,
        on_kill: impl FnMut(Vec3, &[(usize, u32)]),
    ) -> usize {
        self.update_with_impacts(dt, wildlife, is_solid, on_kill, |_| {})
    }

    /// Like [`Self::update`], also invoking `on_terrain_impact` with the stuck position
    /// whenever an arrow impacts and sticks into solid terrain.
    pub fn update_with_impacts(
        &mut self,
        dt: f32,
        wildlife: &mut WildlifeSystem,
        is_solid: impl Fn(Vec3) -> bool,
        mut on_kill: impl FnMut(Vec3, &[(usize, u32)]),
        mut on_terrain_impact: impl FnMut(Vec3),
    ) -> usize {
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return 0;
        }

        let mut hit_count = 0usize;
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
                    hit_count += 1;
                    let eff_dmg = if wildlife
                        .entity_kind(ent_idx)
                        .is_some_and(crate::wildlife::WildlifeKind::is_crystal_armored)
                    {
                        if arrow.kind == ArrowKind::Crystal {
                            arrow.damage.max(5)
                        } else {
                            1
                        }
                    } else {
                        arrow.damage
                    };
                    if let Some((drop_pos, drops)) =
                        wildlife.damage_entity(ent_idx, eff_dmg, origin_pos)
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
                    on_terrain_impact(arrow.pos);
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
        hit_count
    }

    /// Collects up to `max_take` stuck arrows within `pickup_radius` of `player_pos`
    /// (after brief grace age). If `max_take == 0`, no arrows are removed.
    #[cfg(test)]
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

    /// Collects stuck arrows within `pickup_radius` of `player_pos` (after brief grace age),
    /// returning `(normal, fire, crystal)` counts so each arrow returns as its exact item type.
    pub fn try_collect_near_by_kind(&mut self, player_pos: Vec3, pickup_radius: f32) -> (u32, u32, u32) {
        let r2 = pickup_radius * pickup_radius;
        let mut normal = 0u32;
        let mut fire = 0u32;
        let mut crystal = 0u32;
        let mut i = 0usize;
        while i < self.arrows.len() {
            let a = &self.arrows[i];
            if a.stuck
                && a.age >= ARROW_PICKUP_MIN_AGE_SECS
                && (a.pos - player_pos).length_squared() <= r2
            {
                match a.kind {
                    ArrowKind::Normal => normal += 1,
                    ArrowKind::Fire => fire += 1,
                    ArrowKind::Crystal => crystal += 1,
                }
                self.arrows.swap_remove(i);
            } else {
                i += 1;
            }
        }
        (normal, fire, crystal)
    }

    /// Collects stuck arrows within `pickup_radius` of `player_pos` (after brief grace age).
    /// Returns the total number of arrows recovered.
    #[cfg(test)]
    pub fn try_collect_near(&mut self, player_pos: Vec3, pickup_radius: f32) -> u32 {
        let (n, f, c) = self.try_collect_near_by_kind(player_pos, pickup_radius);
        n + f + c
    }

    /// Appends GPU instances for all live/stuck arrows into `SPECIES_PROJECTILE_ARROW`.
    pub fn append_flora_instances(&self, flora_lists: &mut [Vec<FloraInstance>]) {
        let Some(list) = flora_lists.get_mut(SPECIES_PROJECTILE_ARROW) else {
            return;
        };
        for a in &self.arrows {
            let color = match a.kind {
                ArrowKind::Normal => [1.0, 1.0, 1.0],
                ArrowKind::Fire => [1.8, 0.85, 0.25],
                ArrowKind::Crystal => [0.35, 1.45, 1.85],
            };
            list.push(FloraInstance {
                pos_scale: [a.pos.x, a.pos.y, a.pos.z, 1.0],
                rot_color: [
                    Self::pack_arrow_euler(a.yaw, a.pitch),
                    color[0],
                    color[1],
                    color[2],
                ],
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
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO,
            hitstop_t: 0.0,
            hop_y: 0.0,
            hop_vy: 0.0,
            windup_t: 0.0,
            stun_t: 0.0,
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

        let mut impacts = Vec::new();
        for _ in 0..20 {
            proj.update_with_impacts(
                0.05,
                &mut wl,
                |p| p.y <= 3.0,
                |_, _| {},
                |pos| impacts.push(pos),
            );
        }
        assert_eq!(proj.arrows.len(), 1);
        assert!(proj.arrows[0].stuck, "arrow should stick in terrain");
        assert_eq!(proj.arrows[0].vel, Vec3::ZERO);
        assert_eq!(impacts.len(), 1, "terrain impact callback should fire once");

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

    /// Mirrors `shaders/flora.vert:311-329` decoding of `0x50000000 | yaw(10b) | tilt(10b) | roll(8b)`
    /// applied to local `+Z` `(0, 0, 1)`.
    fn decode_flora_euler_forward(packed_f32: f32) -> Vec3 {
        let rpack = packed_f32.to_bits();
        assert_eq!(rpack & 0xF000_0000, 0x5000_0000);
        let pi = std::f32::consts::PI;
        let t_yaw = ((rpack & 1023) as f32 / 1023.0 * 2.0 - 1.0) * pi;
        let t_tilt = (((rpack >> 10) & 1023) as f32 / 1023.0) * pi;
        let t_roll = (((rpack >> 20) & 255) as f32 / 255.0 * 2.0 - 1.0) * pi;

        let local = Vec3::Z;
        let (sr, cr) = t_roll.sin_cos();
        let p1 = Vec3::new(local.x * cr - local.z * sr, local.y, local.x * sr + local.z * cr);
        let (st, ct) = t_tilt.sin_cos();
        let p2 = Vec3::new(p1.x, p1.y * ct - p1.z * st, p1.y * st + p1.z * ct);
        let (tys, tyc) = t_yaw.sin_cos();
        Vec3::new(p2.x * tyc + p2.z * tys, p2.y, -p2.x * tys + p2.z * tyc)
    }

    #[test]
    fn test_arrow_euler_packing_upward_and_downward_pitch() {
        let yaw_samples = [-2.9f32, -1.57, -0.6, 0.0, 0.75, 1.57, 2.8];
        let pitch_samples = [-1.2f32, -0.65, -0.18, 0.0, 0.18, 0.65, 1.2];
        for &yaw in &yaw_samples {
            for &pitch in &pitch_samples {
                let expected = Vec3::new(
                    yaw.sin() * pitch.cos(),
                    pitch.sin(),
                    yaw.cos() * pitch.cos(),
                );
                let computed_yaw = ProjectileSystem::yaw_from_dir(expected.x, expected.z);
                let computed_pitch = ProjectileSystem::pitch_from_vel(expected);
                let packed = ProjectileSystem::pack_arrow_euler(computed_yaw, computed_pitch);
                let decoded = decode_flora_euler_forward(packed);
                let err = (decoded - expected).length();
                assert!(
                    err < 0.02,
                    "yaw={yaw} pitch={pitch}: expected={expected:?} decoded={decoded:?} err={err}"
                );
            }
        }
    }

    #[test]
    fn test_arrow_deals_only_one_damage_to_crystal_golem() {
        let mut wl = WildlifeSystem::new();
        wl.entities.push(WildlifeEntity {
            kind: WildlifeKind::CrystalGolem,
            pos: Vec3::new(0.0, 10.0, 6.0),
            yaw: 0.0,
            hp: 20,
            fleeing: false,
            grazing: false,
            timer: 2.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO,
            hitstop_t: 0.0,
            hop_y: 0.0,
            hop_vy: 0.0,
            windup_t: 0.0,
            stun_t: 0.0,
        });
        let mut proj = ProjectileSystem::new();
        proj.spawn_arrow(Vec3::new(0.0, 10.56, 0.0), Vec3::Z, 1.0);
        let mut hits = 0;
        for _ in 0..20 {
            hits += proj.update(0.016, &mut wl, |_| false, |_, _| {});
            if hits > 0 {
                break;
            }
        }
        assert_eq!(hits, 1, "arrow should hit CrystalGolem");
        assert_eq!(wl.entities[0].hp, 19, "arrow should deal only 1 damage to CrystalGolem");
    }

    #[test]
    fn test_crystal_arrow_pierces_golem_and_fire_arrow_light_positions() {
        let mut wl = WildlifeSystem::new();
        wl.entities.push(WildlifeEntity {
            kind: WildlifeKind::CrystalGolem,
            pos: Vec3::new(0.0, 10.0, 6.0),
            yaw: 0.0,
            hp: 20,
            fleeing: false,
            grazing: false,
            timer: 2.0,
            bob_phase: 0.0,
            tint: [1.0, 1.0, 1.0],
            hit_flash_t: 0.0,
            attack_cd_t: 0.0,
            kb_vel: Vec3::ZERO,
            hitstop_t: 0.0,
            hop_y: 0.0,
            hop_vy: 0.0,
            windup_t: 0.0,
            stun_t: 0.0,
        });
        let mut proj = ProjectileSystem::new();
        proj.spawn_arrow_kind(Vec3::new(0.0, 10.56, 0.0), Vec3::Z, 1.0, ArrowKind::Crystal);
        let mut hits = 0;
        for _ in 0..20 {
            hits += proj.update(0.016, &mut wl, |_| false, |_, _| {});
            if hits > 0 {
                break;
            }
        }
        assert_eq!(hits, 1, "crystal arrow should hit CrystalGolem");
        assert!(
            wl.entities[0].hp <= 15,
            "crystal arrow should deal >= 5 damage to CrystalGolem, hp={}",
            wl.entities[0].hp
        );

        let mut fire_proj = ProjectileSystem::new();
        for i in 0..5 {
            fire_proj.spawn_arrow_kind(
                Vec3::new(i as f32, 5.0, 0.0),
                Vec3::new(0.0, -0.5, 1.0),
                0.5,
                ArrowKind::Fire,
            );
        }
        for _ in 0..20 {
            fire_proj.update(0.05, &mut wl, |p| p.y <= 3.0, |_, _| {});
        }
        let lights = fire_proj.fire_arrow_light_positions();
        assert_eq!(lights.len(), 4, "fire_arrow_light_positions should cap at 4");
        assert!(fire_proj.arrows.iter().all(|a| a.stuck));
    }

    #[test]
    fn test_try_collect_near_by_kind_preserves_arrow_types() {
        let mut proj = ProjectileSystem::new();
        proj.spawn_arrow_kind(Vec3::new(0.0, 1.0, 0.0), Vec3::Z, 0.5, ArrowKind::Normal);
        proj.spawn_arrow_kind(Vec3::new(0.2, 1.0, 0.0), Vec3::Z, 0.5, ArrowKind::Fire);
        proj.spawn_arrow_kind(Vec3::new(0.4, 1.0, 0.0), Vec3::Z, 0.5, ArrowKind::Crystal);
        for a in &mut proj.arrows {
            a.stuck = true;
            a.age = ARROW_PICKUP_MIN_AGE_SECS + 0.1;
        }
        let got = proj.try_collect_near_by_kind(Vec3::new(0.2, 1.0, 0.0), 1.5);
        assert_eq!(got, (1, 1, 1));
        assert!(proj.arrows.is_empty());
    }
}
