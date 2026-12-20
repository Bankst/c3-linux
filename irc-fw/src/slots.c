// SPDX-License-Identifier: GPL-2.0-or-later
/* The two app slots and the update. See slots.h. */
#include "slots.h"

/* CRC-32 (IEEE, as zlib), 4 bits at a time: small for the stage. */
static const uint32_t crc_nibble[16] = {
	0x00000000u, 0x1DB71064u, 0x3B6E20C8u, 0x26D930ACu,
	0x76DC4190u, 0x6B6B51F4u, 0x4DB26158u, 0x5005713Cu,
	0xEDB88320u, 0xF00F9344u, 0xD6D6A3E8u, 0xCB61B38Cu,
	0x9B64C2B0u, 0x86D3D2D4u, 0xA00AE278u, 0xBDBDF21Cu,
};

uint32_t crc32_update(uint32_t crc, const uint8_t *p, uint32_t n)
{
	crc = ~crc;
	while (n--) {
		crc ^= *p++;
		crc = (crc >> 4) ^ crc_nibble[crc & 15];
		crc = (crc >> 4) ^ crc_nibble[crc & 15];
	}
	return ~crc;
}

static uint32_t rd32(uint32_t addr)
{
	const uint8_t *p = hw_flash_ptr(addr);

	return p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 |
	       (uint32_t)p[3] << 24;
}

static uint16_t rd16(uint32_t addr)
{
	const uint8_t *p = hw_flash_ptr(addr);

	return (uint16_t)(p[0] | p[1] << 8);
}

uint32_t slot_base(int slot)
{
	return slot ? SLOT_B : SLOT_A;
}

static uint32_t state_addr(int slot, int word)
{
	return slot_base(slot) + SLOT_STATE_OFF + 2u * (uint32_t)word;
}

int slot_image_ok(int slot)
{
	uint32_t base = slot_base(slot);
	uint32_t len = rd32(base + IMG_HDR_OFF + 8);
	uint32_t sp = rd32(base), pc = rd32(base + 4);
	const uint8_t *p = hw_flash_ptr(base);
	uint32_t crc;

	if (rd32(base + IMG_HDR_OFF) != IMG_MAGIC ||
	    rd32(base + IMG_HDR_OFF + 4) != base)
		return 0;
	if (len < IMG_MIN || len > IMG_MAX || len % 4)
		return 0;
	if (sp <= RAM_BASE || sp > RAM_BASE + RAM_SIZE || sp % 4)
		return 0;
	if (!(pc & 1) || pc - 1 < base + IMG_MIN || pc - 1 >= base + len)
		return 0;
	crc = crc32_update(0, p, IMG_CRC_OFF);
	crc = crc32_update(crc, p + IMG_CRC_OFF + 4, len - IMG_CRC_OFF - 4);
	return crc == rd32(base + IMG_CRC_OFF);
}

int slot_info(int slot, uint16_t *seq, uint8_t *tries)
{
	uint16_t s = rd16(state_addr(slot, 0));
	uint8_t t = 0;
	int f = 0, i;

	for (i = 0; i < SLOT_TRIES; i++)
		if (rd16(state_addr(slot, 3 + i)) != 0xFFFF)
			t++;
	if (slot_image_ok(slot))
		f |= SLOT_IMG_OK;
	if (s != 0xFFFF && s != 0 &&
	    rd16(state_addr(slot, SLOT_W_CHECK)) == (uint16_t)~s)
		f |= SLOT_COMMITTED;
	if (rd16(state_addr(slot, 1)) == 0)
		f |= SLOT_CONFIRMED;
	if (rd16(state_addr(slot, 2)) != 0xFFFF)
		f |= SLOT_FAILED;
	if ((f & SLOT_IMG_OK) && (f & SLOT_COMMITTED) && !(f & SLOT_FAILED) &&
	    ((f & SLOT_CONFIRMED) || t < SLOT_TRIES))
		f |= SLOT_BOOTABLE;
	if (seq)
		*seq = s;
	if (tries)
		*tries = t;
	return f;
}

int slot_choose(void)
{
	int best = -1, flags = 0, f, s;
	uint16_t best_seq = 0, seq;
	uint8_t tries = 0, t;

	for (s = 0; s < 2; s++) {
		f = slot_info(s, &seq, &t);
		if ((f & SLOT_BOOTABLE) && (best < 0 || seq > best_seq)) {
			best = s;
			best_seq = seq;
			flags = f;
			tries = t;
		}
	}
	/* A try of a new image: SLOT_TRIES starts without a confirmation
	 * make the slot not bootable. */
	if (best >= 0 && !(flags & SLOT_CONFIRMED))
		hw_flash_write16(state_addr(best, 3 + tries), 0);
	return best;
}

int slot_confirm(int slot)
{
	/* Not "== 0xFFFF": a write cut by a power loss leaves other values.
	 * Writing 0 is always allowed. */
	if (rd16(state_addr(slot, 1)) != 0)
		return hw_flash_write16(state_addr(slot, 1), 0);
	return 1;
}

int slot_rollback(int running)
{
	int other = slot_info(!running, 0, 0);

	/* Only to an image that is known to work: a trial image that then
	 * failed would leave no bootable slot. */
	if (!(other & SLOT_BOOTABLE) || !(other & SLOT_CONFIRMED))
		return 0;
	return hw_flash_write16(state_addr(running, 2), 0);
}

int upd_begin(struct upd *u, int running, uint32_t base, uint32_t len,
	      uint32_t crc)
{
	int target = !running;

	int f = slot_info(running, 0, 0);

	u->active = 0;
	/* The running image must stay bootable: it is the way back. */
	if (!(f & SLOT_CONFIRMED) || (f & SLOT_FAILED))
		return UPD_RUNNING;
	if (base != slot_base(target))
		return UPD_SLOT;
	if (len < IMG_MIN || len > IMG_MAX || len % 4)
		return UPD_LEN;
	/* First make the old image bad (writing 0 is always allowed): a
	 * state page erase cut by a power loss could otherwise bring back an
	 * old image that was rolled back. Then the state page: a part-written
	 * slot is then never committed. */
	if (!hw_flash_write16(base + IMG_HDR_OFF, 0) ||
	    !hw_flash_write16(base + IMG_HDR_OFF + 2, 0))
		return UPD_FLASH;
	hw_wdg_kick();
	if (!hw_flash_erase(state_addr(target, 0)))
		return UPD_FLASH;
	u->slot = (uint8_t)target;
	u->len = len;
	u->crc = crc;
	u->next = 0;
	u->erased = 0;
	u->active = 1;
	return UPD_OK;
}

int upd_data(struct upd *u, uint32_t off, const uint8_t *d, int n)
{
	uint32_t base = slot_base(u->slot);
	int i;

	if (!u->active)
		return UPD_STATE;
	if (off != u->next)
		return UPD_OFFSET;
	if (n <= 0 || n % 2 || off + (uint32_t)n > u->len)
		return UPD_LEN;
	for (i = 0; i < n; i += 2) {
		uint32_t pos = off + (uint32_t)i;
		uint16_t v = (uint16_t)(d[i] | d[i + 1] << 8);

		while (pos >= u->erased * FLASH_PAGE) {
			hw_wdg_kick();
			if (!hw_flash_erase(base + u->erased * FLASH_PAGE)) {
				u->active = 0;
				return UPD_FLASH;
			}
			u->erased++;
		}
		if (v != 0xFFFF && !hw_flash_write16(base + pos, v)) {
			u->active = 0;
			return UPD_FLASH;
		}
	}
	u->next = off + (uint32_t)n;
	return UPD_OK;
}

int upd_end(struct upd *u, int running)
{
	uint32_t base = slot_base(u->slot);
	uint16_t seq;

	if (!u->active)
		return UPD_STATE;
	if (u->next != u->len)
		return UPD_OFFSET;
	u->active = 0;
	hw_wdg_kick();
	if (!slot_image_ok(u->slot) || rd32(base + IMG_HDR_OFF + 8) != u->len ||
	    rd32(base + IMG_CRC_OFF) != u->crc)
		return UPD_CHECK;
	slot_info(running, &seq, 0);
	if (seq >= 0xFFFE)
		return UPD_CHECK;
	seq++;
	if (!hw_flash_write16(state_addr(u->slot, 0), seq) ||
	    !hw_flash_write16(state_addr(u->slot, SLOT_W_CHECK), (uint16_t)~seq))
		return UPD_FLASH;
	return UPD_OK;
}
