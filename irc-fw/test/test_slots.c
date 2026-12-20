// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * Host test of the slots and the update (src/slots.c) on a simulated
 * flash. With file arguments (irc-swd.bin irc-b.bin from `make fw`), it
 * also loads the real images: the stage must pick slot A, and an update
 * with the slot B image must give a good slot B.
 */
#include <stdio.h>
#include <string.h>

#include "../src/slots.h"
#include "flashsim.h"

static int fails;

#define CHECK(cond) do { \
	if (!(cond)) { printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond); fails++; } \
} while (0)

static uint8_t img[2][IMG_MAX];

static void put32(uint8_t *p, uint32_t v)
{
	p[0] = (uint8_t)v;
	p[1] = (uint8_t)(v >> 8);
	p[2] = (uint8_t)(v >> 16);
	p[3] = (uint8_t)(v >> 24);
}

/* A test image of `len` bytes for the slot at `base`. */
static void make_image(uint8_t *p, uint32_t base, uint32_t len, uint8_t seed)
{
	uint32_t i, crc;

	for (i = 0; i < len; i++)
		p[i] = (uint8_t)(i * 7 + seed);
	put32(p, RAM_BASE + RAM_SIZE);
	put32(p + 4, base + IMG_MIN + 1);
	put32(p + IMG_HDR_OFF, IMG_MAGIC);
	put32(p + IMG_HDR_OFF + 4, base);
	put32(p + IMG_HDR_OFF + 8, len);
	crc = crc32_update(0, p, IMG_CRC_OFF);
	crc = crc32_update(crc, p + IMG_CRC_OFF + 4, len - IMG_CRC_OFF - 4);
	put32(p + IMG_CRC_OFF, crc);
}

static uint32_t crc_of(const uint8_t *p)
{
	return p[IMG_CRC_OFF] | (uint32_t)p[IMG_CRC_OFF + 1] << 8 |
	       (uint32_t)p[IMG_CRC_OFF + 2] << 16 |
	       (uint32_t)p[IMG_CRC_OFF + 3] << 24;
}

/* A committed and confirmed image with `seq` in a slot. */
static void install(int slot, const uint8_t *p, uint32_t len, uint16_t seq)
{
	uint8_t *st = sim_at(slot_base(slot) + SLOT_STATE_OFF);

	memcpy(sim_at(slot_base(slot)), p, len);
	st[0] = (uint8_t)seq;
	st[1] = (uint8_t)(seq >> 8);
	st[2] = 0;
	st[3] = 0;
	st[2 * SLOT_W_CHECK] = (uint8_t)~seq;
	st[2 * SLOT_W_CHECK + 1] = (uint8_t)(~seq >> 8);
}

/* The first load by SWD: the image in slot A, seq 1, confirmed. */
static void install_a(const uint8_t *p, uint32_t len)
{
	install(0, p, len, 1);
}

/* An update of the slot that does not run, in parts of `chunk` bytes. */
static int update(int running, const uint8_t *p, uint32_t len, int chunk)
{
	struct upd u;
	uint32_t base = slot_base(!running), off;
	int st;

	st = upd_begin(&u, running, base, len, crc_of(p));
	if (st)
		return st;
	for (off = 0; off < len; off += (uint32_t)chunk) {
		int n = len - off < (uint32_t)chunk ? (int)(len - off) : chunk;

		st = upd_data(&u, off, p + off, n);
		if (st)
			return st;
	}
	return upd_end(&u, running);
}

static void test_crc(void)
{
	/* The check value of CRC-32 (as zlib.crc32), also in two parts. */
	const uint8_t *s = (const uint8_t *)"123456789";

	CHECK(crc32_update(0, s, 9) == 0xCBF43926u);
	CHECK(crc32_update(crc32_update(0, s, 4), s + 4, 5) == 0xCBF43926u);
}

static void test_choose(void)
{
	uint16_t seq;
	uint8_t tries;
	int f;

	sim_reset();
	CHECK(slot_choose() == -1);          /* empty: the stock loader */

	make_image(img[0], SLOT_A, 8192, 1);
	install_a(img[0], 8192);
	sim_writes = 0;
	CHECK(slot_choose() == 0);
	CHECK(slot_choose() == 0);
	CHECK(sim_writes == 0);              /* a confirmed slot: no writes */
	f = slot_info(0, &seq, &tries);
	CHECK(f == (SLOT_IMG_OK | SLOT_COMMITTED | SLOT_CONFIRMED | SLOT_BOOTABLE));
	CHECK(seq == 1 && tries == 0);
	CHECK(!(slot_info(1, 0, 0) & SLOT_BOOTABLE));

	/* A bad byte in slot A: nothing to start. */
	sim_at(SLOT_A + 5000)[0] ^= 1;
	CHECK(!slot_image_ok(0));
	CHECK(slot_choose() == -1);
	sim_at(SLOT_A + 5000)[0] ^= 1;
	CHECK(slot_choose() == 0);
}

static void test_update(void)
{
	uint16_t seq;
	uint8_t tries;
	int f, i;

	sim_reset();
	make_image(img[0], SLOT_A, 8192, 1);
	make_image(img[1], SLOT_B, 9000, 2);
	install_a(img[0], 8192);

	/* An update to slot B: 128-byte parts, the last one shorter. */
	CHECK(update(0, img[1], 9000, 128) == UPD_OK);
	CHECK(sim_kicks > 0);
	f = slot_info(1, &seq, &tries);
	CHECK(f == (SLOT_IMG_OK | SLOT_COMMITTED | SLOT_BOOTABLE));
	CHECK(seq == 2);

	/* Three starts without a confirmation, then back to slot A. */
	for (i = 0; i < SLOT_TRIES; i++) {
		CHECK(slot_choose() == 1);
		slot_info(1, 0, &tries);
		CHECK(tries == i + 1);
	}
	CHECK(slot_choose() == 0);
	CHECK(slot_choose() == 0);

	/* Again, and this time the new image confirms at its first start. */
	CHECK(update(0, img[1], 9000, 240) == UPD_OK);
	CHECK(slot_choose() == 1);
	slot_confirm(1);
	sim_writes = 0;
	CHECK(slot_choose() == 1);
	CHECK(slot_choose() == 1);
	CHECK(sim_writes == 0);
	slot_confirm(1);
	CHECK(sim_writes == 0);              /* confirmed once only */

	/* The next update goes to slot A, with seq 3. */
	make_image(img[0], SLOT_A, 4096, 3);
	CHECK(update(1, img[0], 4096, 64) == UPD_OK);
	slot_info(0, &seq, 0);
	CHECK(seq == 3);
	CHECK(slot_choose() == 0);
	slot_confirm(0);

	/* Rollback from A to B. */
	CHECK(slot_rollback(0));
	CHECK(slot_choose() == 1);
	CHECK(slot_info(0, 0, 0) & SLOT_FAILED);
	/* No rollback when the other slot is not bootable. */
	CHECK(!slot_rollback(1));
	/* No update while the running slot is marked failed: it is the way
	 * back. */
	CHECK(slot_rollback(1) == 0);
	{
		struct upd u2;

		CHECK(upd_begin(&u2, 0, SLOT_B, 4096, 0) == UPD_RUNNING);
	}
	/* An update clears the failed mark of the slot it writes. */
	CHECK(update(1, img[0], 4096, 128) == UPD_OK);
	CHECK(!(slot_info(0, 0, 0) & SLOT_FAILED));
	slot_info(0, &seq, 0);
	CHECK(seq == 3);                     /* B (seq 2) + 1 */
}

static void test_update_errors(void)
{
	struct upd u = { 0 };
	uint8_t d[4] = { 1, 2, 3, 4 };

	sim_reset();
	make_image(img[0], SLOT_A, 8192, 1);
	make_image(img[1], SLOT_B, 9000, 2);
	install_a(img[0], 8192);

	CHECK(upd_data(&u, 0, d, 4) == UPD_STATE);
	CHECK(upd_begin(&u, 0, SLOT_A, 9000, 0) == UPD_SLOT);   /* the running one */
	CHECK(upd_begin(&u, 0, SLOT_B, 9002, 0) == UPD_LEN);    /* not 4-byte */
	CHECK(upd_begin(&u, 0, SLOT_B, IMG_MAX + 4, 0) == UPD_LEN);
	CHECK(upd_begin(&u, 0, SLOT_B, 16, 0) == UPD_LEN);
	CHECK(upd_begin(&u, 0, SLOT_B, 9000, crc_of(img[1])) == UPD_OK);
	CHECK(upd_data(&u, 4, d, 4) == UPD_OFFSET);
	CHECK(upd_data(&u, 0, d, 3) == UPD_LEN);
	CHECK(upd_end(&u, 0) == UPD_OFFSET);                    /* not all data */
	CHECK(upd_data(&u, 0, img[1], 128) == UPD_OK);
	CHECK(upd_data(&u, 0, img[1], 128) == UPD_OFFSET);      /* repeated */
	CHECK(u.next == 128);

	/* A wrong CRC in the begin packet: the data is written but never
	 * committed. */
	CHECK(upd_begin(&u, 0, SLOT_B, 9000, crc_of(img[1]) ^ 1) == UPD_OK);
	CHECK(upd_data(&u, 0, img[1], 9000) == UPD_OK);
	CHECK(upd_end(&u, 0) == UPD_CHECK);
	CHECK(!(slot_info(1, 0, 0) & SLOT_COMMITTED));
	CHECK(slot_choose() == 0);

	/* Data that does not match its header CRC. */
	img[1][3000] ^= 0x40;
	CHECK(update(0, img[1], 9000, 128) == UPD_CHECK);
	img[1][3000] ^= 0x40;
	CHECK(slot_choose() == 0);

	/* No update while the running image is not confirmed. */
	CHECK(update(0, img[1], 9000, 128) == UPD_OK);
	/* No rollback from A to B while B is not confirmed. */
	CHECK(!slot_rollback(0));
	CHECK(slot_choose() == 1);
	CHECK(upd_begin(&u, 1, SLOT_A, 8192, crc_of(img[0])) == UPD_RUNNING);
}

/* The power goes in each flash operation of an update. Slot A must stay
 * bootable. Slot B has an older image, also one that was rolled back
 * (failed): it must never start again. B may start only with the whole
 * new image, as a new image on trial (the cut came in the last write). */
static void test_power_cut(void)
{
	int ops, total, cuts = 0, failed;

	sim_reset();
	make_image(img[0], SLOT_A, 8192, 1);
	make_image(img[1], SLOT_B, 3000, 2);
	install(0, img[0], 8192, 3);
	sim_writes = sim_erases = 0;
	CHECK(update(0, img[1], 3000, 128) == UPD_OK);
	total = sim_writes + sim_erases;

	for (failed = 0; failed < 2; failed++) {
		for (ops = 0; ops < total; ops++) {
			int s;

			sim_reset();
			/* A runs (seq 3). B has the older image (seq 2). */
			install(0, img[0], 8192, 3);
			install(1, img[1], 3000, 2);
			if (failed)
				sim_at(SLOT_B + SLOT_STATE_OFF + 4)[0] = 0;
			sim_ops_left = ops;
			update(0, img[1], 3000, 128);
			sim_ops_left = -1;
			if (!(slot_info(0, 0, 0) & SLOT_BOOTABLE))
				cuts++;
			s = slot_choose();
			if (s == 1 && (memcmp(sim_at(SLOT_B), img[1], 3000) ||
				       (slot_info(1, 0, 0) & SLOT_CONFIRMED)))
				s = -1;
			if (s < 0) {
				printf("cut in operation %d (B failed %d): bad\n",
				       ops, failed);
				cuts++;
			}
		}
	}
	CHECK(cuts == 0);
	printf("power cut in each of %d flash operations: no bad start\n", total);

	/* A cut confirmation write: the next one still works. */
	sim_reset();
	install_a(img[0], 8192);
	CHECK(update(0, img[1], 3000, 128) == UPD_OK);
	CHECK(slot_choose() == 1);
	sim_ops_left = 0;
	CHECK(!slot_confirm(1));
	sim_ops_left = -1;
	CHECK(!(slot_info(1, 0, 0) & SLOT_CONFIRMED));
	CHECK(slot_confirm(1));
	CHECK(slot_info(1, 0, 0) & SLOT_CONFIRMED);

	/* A cut rollback: one of the two still starts. */
	sim_ops_left = 0;
	slot_rollback(1);
	sim_ops_left = -1;
	CHECK(slot_choose() >= 0);
}

static long load(const char *path, uint8_t *buf, long max)
{
	FILE *f = fopen(path, "rb");
	long n;

	if (!f) {
		printf("FAIL: cannot open %s\n", path);
		fails++;
		return 0;
	}
	n = (long)fread(buf, 1, (size_t)max, f);
	fclose(f);
	return n;
}

/* The images of `make fw`. */
static void test_files(const char *swd, const char *b)
{
	static uint8_t buf[SIM_SIZE];
	long n;

	sim_reset();
	n = load(swd, buf, SIM_SIZE);
	CHECK(n == STAGE_SIZE + 2 * SLOT_SIZE);
	memcpy(sim_at(STAGE_BASE), buf, (size_t)n);
	CHECK(slot_choose() == 0);
	CHECK(slot_info(0, 0, 0) & SLOT_CONFIRMED);
	n = load(b, buf, IMG_MAX);
	CHECK(n > (long)IMG_MIN && n % 4 == 0);
	CHECK(update(0, buf, (uint32_t)n, 128) == UPD_OK);
	CHECK(slot_choose() == 1);
	printf("files: %s starts slot A, %s (%ld bytes) updates slot B\n",
	       swd, b, n);
}

int main(int argc, char **argv)
{
	test_crc();
	test_choose();
	test_update();
	test_update_errors();
	test_power_cut();
	if (argc == 3)
		test_files(argv[1], argv[2]);
	printf("slots: %d failed\n", fails);
	return fails != 0;
}
