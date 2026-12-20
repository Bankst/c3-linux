# SPDX-License-Identifier: GPL-2.0-or-later
# IR controller firmware. Build on the build host:
#   make test     host tests of the portable code
#   make fw       out/irc.elf, out/irc.bin (app at 0x08003800)
CC_HOST ?= gcc
CC_ARM ?= arm-none-eabi-gcc
OBJCOPY ?= arm-none-eabi-objcopy
PORTABLE = src/irdecode.c src/link.c src/proto.c src/irtx.c src/irkeys.c
ARM_FLAGS = -mcpu=cortex-m3 -mthumb -Os -std=c99 -Wall -Wextra -Werror \
	-ffunction-sections -fdata-sections -ffreestanding -g
HOST_FLAGS = -std=c99 -Wall -Wextra -Werror -O2

all: test fw

test/vectors.h: test/vectors.py
	python3 test/vectors.py > $@

test: test/vectors.h
	mkdir -p out
	$(CC_HOST) $(HOST_FLAGS) -o out/test_decode test/test_decode.c src/irdecode.c
	$(CC_HOST) $(HOST_FLAGS) -o out/test_proto test/test_proto.c $(PORTABLE)
	out/test_decode | tail -1
	out/test_proto

fw:
	mkdir -p out
	$(CC_ARM) $(ARM_FLAGS) -nostdlib -T src/link.ld -Wl,--gc-sections \
		-Wl,-Map=out/irc.map -o out/irc.elf src/startup.c src/main.c \
		$(PORTABLE) -lgcc
	$(OBJCOPY) -O binary out/irc.elf out/irc.bin
	arm-none-eabi-size out/irc.elf

clean:
	rm -rf out

.PHONY: all test fw clean
