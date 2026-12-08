#ifndef MAGICBOOKARTD_BOOT_LOGO_H
#define MAGICBOOKARTD_BOOT_LOGO_H

#include <linux/ioctl.h>
#include <linux/types.h>

struct magicbookartd_boot_logo_info {
	__u32 capacity;
	__u32 flags;
};

#define MAGICBOOKARTD_BOOT_LOGO_ACPI_NVS 0x1U
#define MAGICBOOKARTD_BOOT_LOGO_GET_INFO _IOR('M', 0, struct magicbookartd_boot_logo_info)
#define MAGICBOOKARTD_BOOT_LOGO_VALIDATE _IO('M', 1)
#define MAGICBOOKARTD_BOOT_LOGO_RESET _IO('M', 2)

#ifdef __KERNEL__
struct wmi_device;

int magicbookartd_boot_logo_register(struct wmi_device *wdev);
#endif

#endif
