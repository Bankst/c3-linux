// SPDX-License-Identifier: GPL-2.0-or-later
/* Host test of src/irdecode.c with the frames of test/vectors.h. */
#include <stdio.h>
#include <stdint.h>

#include "../src/irdecode.h"
#include "vectors.h"

int main(void)
{
	int fail = 0;
	size_t i;

	for (i = 0; i < sizeof(vectors) / sizeof(vectors[0]); i++) {
		const struct vector *v = &vectors[i];
		struct ir_frame f = { 0 };
		int ok;

		ir_decode(v->t, v->n, &f);
		ok = f.proto == v->proto;
		if (ok && v->proto && !(v->repeat && v->proto == 1))
			ok = f.address == v->address && f.command == v->command &&
			     f.toggle == v->toggle && f.repeat == v->repeat;
		if (ok && v->repeat)
			ok = f.repeat == 1;
		printf("%-4s %-36s -> %-9s a=0x%X c=0x%X t=%u r=%u\n",
		       ok ? "ok" : "FAIL", v->name, ir_proto_name(f.proto),
		       f.address, f.command, f.toggle, f.repeat);
		fail += !ok;
	}
	printf("%d of %zu failed\n", fail,
	       sizeof(vectors) / sizeof(vectors[0]));
	return fail != 0;
}
