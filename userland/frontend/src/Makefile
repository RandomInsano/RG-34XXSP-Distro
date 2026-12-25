# make BUILD=folder RETRO=folder with libretro.h
OPT ?= -O2
BUILD ?= build
RETRO ?= $(firstword $(dir $(wildcard /work/*/libretro-common/include/libretro.h /work/*/libretro/libretro-common/include/libretro.h /work/*/src/drivers/libretro/libretro-common/include/libretro.h)))
CFLAGS = -std=gnu11 -g $(OPT) $(SAN) -Wall -Wextra -Wno-unused-result -Wno-format-truncation -isystem $(RETRO) $(shell pkg-config --cflags libdrm libarchive alsa)
OBJ = $(patsubst %.c,$(BUILD)/%.o,$(wildcard *.c))

$(BUILD)/rg-front: $(OBJ)
	$(CC) $(SAN) -o $@ $^ $(shell pkg-config --libs libdrm libarchive alsa) -lz -lm -ldl -lpthread
$(BUILD)/%.o: %.c front.h | $(BUILD)
	$(CC) $(CFLAGS) -c -o $@ $<
$(BUILD):
	mkdir -p $@
