use world::{blocks, HEIGHT, MIN_Y};

use crate::{bed::facing_from_yaw, Server};

impl Server {
    pub(super) fn place_door(&mut self, id: u32, pos: [i32; 3], state: u16) {
        let [x, y, z] = pos;
        let client = &self.clients[&id];
        let facing = facing_from_yaw(client.yaw) ^ 1;
        let upper_pos = [x, y + 1, z];
        let replaceable = self.world.get_block(x, y, z).is_some_and(|old| {
            matches!(old, blocks::AIR | blocks::SHORT_GRASS) || blocks::is_water(old)
        });
        if !matches!(
            blocks::door_facing_half_open(state),
            Some((_, false, false))
        ) || !replaceable
            || y >= MIN_Y + HEIGHT - 1
            || !self.within_reach(client.pos, upper_pos)
            || self.world.get_block(x, y + 1, z) != Some(blocks::AIR)
            || !self.world.has_full_face([x, y - 1, z], 1)
        {
            self.reject_place(id, pos);
            return;
        }
        let state = blocks::door_state(blocks::block(state).unwrap().first, facing, false, false);
        let (_, upper) = blocks::door_partner(pos, state).unwrap();
        self.edit_block(id, pos, state, false, true, false);
        self.edit_block(id, upper_pos, upper, false, false, false);
    }

    pub(super) fn use_door(&mut self, id: u32, pos: [i32; 3], state: u16, allowed: bool) {
        let ([px, py, pz], other) = blocks::door_partner(pos, state).unwrap();
        if !allowed
            || !self.clients[&id].sent.contains(&(px >> 4, pz >> 4))
            || self.world.get_block(px, py, pz) != Some(other)
        {
            self.stats.packets_rejected += 1;
            self.correct_block(id, pos[0], pos[1], pos[2]);
            self.correct_block(id, px, py, pz);
            return;
        }
        self.villager_doors.remove(&[px, py.min(pos[1]), pz]);
        self.toggle_door(pos, state);
    }

    pub(super) fn toggle_door(&mut self, pos: [i32; 3], state: u16) -> bool {
        let Some((partner @ [px, py, pz], other)) = blocks::door_partner(pos, state) else {
            return false;
        };
        if self.world.get_block(pos[0], pos[1], pos[2]) != Some(state)
            || self.world.get_block(px, py, pz) != Some(other)
        {
            return false;
        }
        let mut updates = [(pos, state ^ 1), (partner, other ^ 1)];
        updates.sort_by_key(|(pos, _)| pos[1]);
        for ([x, y, z], new) in updates {
            self.world.set_block(x, y, z, new);
        }
        for (pos, new) in updates {
            self.abort_digs_at(pos);
            self.finish_block_change(pos, new, false);
        }
        true
    }

    pub(super) fn on_door_removed(&mut self, pos: [i32; 3], old: u16, exploded: bool) {
        let (partner @ [x, y, z], other) = blocks::door_partner(pos, old).unwrap();
        if self.world.get_block(x, y, z).map(|state| state & !1) == Some(other & !1) {
            self.world.set_block(x, y, z, blocks::AIR);
            self.abort_digs_at(partner);
            self.finish_block_change(partner, blocks::AIR, exploded);
        }
    }
}
