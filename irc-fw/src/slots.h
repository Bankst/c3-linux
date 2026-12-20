/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The two app slots and the update, without hardware access. The start
 * stage uses slot_choose(), the app uses the rest.
 *
 * Image header (at slot + 0xEC, after the vectors):
 *   magic "C3IR", base (the slot it is linked for), len (bytes, a
 *   multiple of 4), crc (CRC-32 of the image without these 4 bytes),
 *   version (16 bytes of text).
 *
 * State page (the last page of the slot), 16-bit words, 0xFFFF = not set:
 *   [0] seq        set when the update is complete: higher is newer
 *   [1] confirmed  0 when the app talked to the OUT
 *   [2] failed     0 when the image must not start again (rollback)
 *   [3..5] tries   one word set to 0 at each start of an unconfirmed image
 *   [6] check      ~seq, written after seq: a seq write cut by a power
 *                  loss does not count
 *
 * The stage starts the bootable slot with the highest seq. A slot is
 * bootable when its image is good, it has a seq, it is not failed, and it
 * is confirmed or has a try left. A new image resets itself when no packet
 * from the OUT comes within 1 s (main.c). So a new image that does not
 * start (fault, hang with the window watchdog, no packet from the OUT)
 * falls back to the old one after SLOT_TRIES starts.
 */
#ifndef SLOTS_H
#define SLOTS_H

#include <stdint.h>

#include "layout.h"

#define FW_VERSION "0.2"

struct img_header {
	uint32_t magic;
	uint32_t base;
	uint32_t len;
	uint32_t crc;
	char version[16];
};

enum {
	UPD_OK = 0,
	UPD_STATE = 1,      /* no update started, or the IR output is busy */
	UPD_SLOT = 2,       /* the image is not for the slot that is free */
	UPD_LEN = 3,
	UPD_OFFSET = 4,     /* the data is not the next part */
	UPD_FLASH = 5,
	UPD_CHECK = 6,      /* the written image is not good */
	UPD_RUNNING = 7,    /* the running image is not confirmed, or failed */
};

struct upd {
	uint8_t active;
	uint8_t slot;
	uint32_t len, crc, next;
	uint32_t erased;    /* image pages erased so far, from the start */
};

/* Slot info flags (slot_info) */
#define SLOT_IMG_OK     0x01
#define SLOT_COMMITTED  0x02
#define SLOT_CONFIRMED  0x04
#define SLOT_FAILED     0x08
#define SLOT_BOOTABLE   0x10
#define SLOT_W_CHECK    (3 + SLOT_TRIES)

/* Hardware side (flash.c, or the host tests). */
const uint8_t *hw_flash_ptr(uint32_t addr);
int hw_flash_erase(uint32_t addr);               /* 1 if done */
int hw_flash_write16(uint32_t addr, uint16_t v); /* 1 if done */
void hw_wdg_kick(void);

uint32_t crc32_update(uint32_t crc, const uint8_t *p, uint32_t n);
uint32_t slot_base(int slot);
int slot_image_ok(int slot);
/* Flags SLOT_*, and the seq and the tries used. */
int slot_info(int slot, uint16_t *seq, uint8_t *tries);
/* The slot to start, or -1. Counts a try of an unconfirmed slot. */
int slot_choose(void);
/* 1 if the slot is confirmed (now or before). */
int slot_confirm(int slot);
/* Marks `running` as failed if the other slot is bootable and confirmed.
 * 1 if done. */
int slot_rollback(int running);

int upd_begin(struct upd *u, int running, uint32_t base, uint32_t len,
	      uint32_t crc);
int upd_data(struct upd *u, uint32_t off, const uint8_t *d, int n);
int upd_end(struct upd *u, int running);

#endif
