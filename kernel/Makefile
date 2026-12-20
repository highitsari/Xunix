# XUNIX kernel build system: builds the ELF, makes a Limine-bootable ISO, and runs it in QEMU.
#
# Requirements: rustup with the nightly or stable toolchain, the rust-src component
# (for building core for x86_64-unknown-none), xorriso, make, git, and qemu-system-x86_64.

TARGET      := x86_64-unknown-none
PROFILE     ?= debug
KERNEL_NAME := xunix-kernel
KERNEL_ELF  := target/$(TARGET)/$(PROFILE)/$(KERNEL_NAME)
ISO_ROOT    := iso_root
ISO         := xunix.iso
LIMINE_DIR  := limine
LIMINE_REPO := https://github.com/limine-bootloader/limine.git
LIMINE_REF  := v8.x-binary

CARGO_FLAGS := --target $(TARGET)
ifeq ($(PROFILE),release)
CARGO_FLAGS += --release
endif

QEMU        ?= qemu-system-x86_64
QEMU_FLAGS  ?= -m 256M -serial stdio -no-reboot -no-shutdown

.PHONY: all build limine iso run run-kernel clean distclean check

all: iso

build:
	cargo build $(CARGO_FLAGS)

# Fetch the Limine prebuilt binaries (BOOTX64.EFI, limine-bios.sys, limine-bios-cd.bin, etc.).
limine:
	if [ ! -d $(LIMINE_DIR) ]; then \
		git clone $(LIMINE_REPO) --branch=$(LIMINE_REF) --depth=1 $(LIMINE_DIR); \
		$(MAKE) -C $(LIMINE_DIR); \
	fi

iso: build limine
	rm -rf $(ISO_ROOT)
	mkdir -p $(ISO_ROOT)/boot $(ISO_ROOT)/EFI/BOOT
	cp $(KERNEL_ELF) $(ISO_ROOT)/boot/xunix-kernel
	cp limine.cfg $(ISO_ROOT)/boot/limine.conf
	cp $(LIMINE_DIR)/limine-bios.sys $(LIMINE_DIR)/limine-bios-cd.bin $(LIMINE_DIR)/limine-uefi-cd.bin $(ISO_ROOT)/boot/
	cp $(LIMINE_DIR)/BOOTX64.EFI $(ISO_ROOT)/EFI/BOOT/
	cp $(LIMINE_DIR)/BOOTIA32.EFI $(ISO_ROOT)/EFI/BOOT/
	xorriso -as mkisofs -R -r -J \
		-b boot/limine-bios-cd.bin \
		-no-emul-boot -boot-load-size 4 -boot-info-table -hfsplus \
		-apm-block-size 2048 -hfsplus-file-creator-type chrp CHRP \
		-hfs-volid XUNIX \
		-eltorito-alt-boot \
		-e boot/limine-uefi-cd.bin \
		-no-emul-boot -isohybrid-gpt-basdat \
		-o $(ISO) $(ISO_ROOT)
	$(LIMINE_DIR)/limine bios-install $(ISO)

# Boot the ISO in QEMU with serial output on this terminal (BIOS mode).
run: iso
	$(QEMU) -cdrom $(ISO) $(QEMU_FLAGS)

# Boot the ELF directly with QEMU's Multiboot loader is not supported by Limine kernels,
# so run-kernel uses the ISO as well; kept as an alias for clarity.
run-kernel: run

# Type-check the kernel without linking.
check:
	cargo check $(CARGO_FLAGS)

clean:
	cargo clean
	rm -rf $(ISO_ROOT) $(ISO)

distclean: clean
	rm -rf $(LIMINE_DIR)
