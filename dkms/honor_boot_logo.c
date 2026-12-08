#include <linux/fs.h>
#include <linux/ioport.h>
#include <linux/kref.h>
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/sizes.h>
#include <linux/slab.h>
#include <linux/uaccess.h>
#include <linux/unaligned.h>
#include <linux/wmi.h>

#include "magicbookartd_boot_logo.h"

#define HONOR_LOGO_WMI_METHOD 1
#define HONOR_LOGO_WMI_GROUP 0x06
#define HONOR_LOGO_WMI_SET 0x01
#define HONOR_LOGO_WMI_QUERY 0x02
#define HONOR_LOGO_RESTORE_DEFAULT 0xde
#define HONOR_LOGO_BMP_HEADER_SIZE 54

struct honor_logo_reply {
	__le32 reserved;
	u8 status;
	u8 capacity_code;
	u8 address[4];
};

struct honor_logo_device {
	struct miscdevice misc;
	struct kref ref;
	struct mutex lock;
	struct wmi_device *wdev;
};

struct honor_logo_file {
	struct honor_logo_device *logo;
	struct mutex lock;
	u8 *bmp;
	size_t length;
};

static int honor_logo_check_nvs(struct resource *region, void *data)
{
	const struct resource *buffer = data;

	return region->start <= buffer->start && region->end >= buffer->end;
}

static int honor_logo_query(struct wmi_device *wdev, struct magicbookartd_boot_logo_info *info)
{
	static const u32 capacities[] = { SZ_128K, SZ_256K, SZ_512K, SZ_512K + SZ_256K, SZ_1M };
	u8 request[64] = { HONOR_LOGO_WMI_GROUP, HONOR_LOGO_WMI_QUERY };
	struct wmi_buffer input = { .length = sizeof(request), .data = request };
	struct wmi_buffer output;
	const struct honor_logo_reply *reply;
	struct resource buffer = { .flags = IORESOURCE_MEM };
	size_t header_size = offsetofend(struct honor_logo_reply, address);
	int ret;

	ret = wmidev_invoke_method(wdev, 0, HONOR_LOGO_WMI_METHOD, &input,
				  &output, header_size);
	if (ret) {
		dev_dbg(&wdev->dev, "boot logo query failed: %d\n", ret);
		return ret;
	}

	reply = output.data;
	dev_dbg(&wdev->dev, "boot logo reply: %zu bytes, header %*ph\n",
		output.length, (int)header_size, reply);
	buffer.start = get_unaligned_le32(reply->address);
	if (!reply->capacity_code && !buffer.start) {
		ret = -ENODATA;
		goto out;
	}
	if (!reply->status || !reply->capacity_code || reply->capacity_code > ARRAY_SIZE(capacities)) {
		ret = -EPROTO;
		goto out;
	}

	info->capacity = capacities[reply->capacity_code - 1];
	if (!buffer.start || buffer.start > U32_MAX - (info->capacity - 1)) {
		ret = -EPROTO;
		goto out;
	}
	buffer.end = buffer.start + info->capacity - 1;
	if (walk_iomem_res_desc(IORES_DESC_ACPI_NV_STORAGE, IORESOURCE_MEM,
				buffer.start, buffer.end, &buffer, honor_logo_check_nvs) == 1)
		info->flags |= MAGICBOOKARTD_BOOT_LOGO_ACPI_NVS;

	dev_dbg(&wdev->dev, "boot logo firmware buffer: %pr, capacity code %u\n",
		&buffer, reply->capacity_code);
out:
	kfree(output.data);
	return ret;
}

static int honor_logo_reset(struct wmi_device *wdev)
{
	u8 request[64] = { HONOR_LOGO_WMI_GROUP, HONOR_LOGO_WMI_SET, HONOR_LOGO_RESTORE_DEFAULT };
	struct wmi_buffer input = { .length = sizeof(request), .data = request };
	struct wmi_buffer output;
	const struct honor_logo_reply *reply;
	int ret;

	ret = wmidev_invoke_method(wdev, 0, HONOR_LOGO_WMI_METHOD, &input,
				  &output, offsetofend(struct honor_logo_reply, status));
	if (ret)
		return ret;

	reply = output.data;
	dev_dbg(&wdev->dev, "boot logo reset status: %#x\n", reply->status);
	ret = reply->status ? -EIO : 0;
	kfree(output.data);
	return ret;
}

static int honor_logo_validate(const u8 *bmp, size_t length)
{
	u32 offset, width, height, image_size;
	u64 pixels_size;

	if (length < HONOR_LOGO_BMP_HEADER_SIZE || bmp[0] != 'B' || bmp[1] != 'M' ||
	    get_unaligned_le32(bmp + 2) != length || get_unaligned_le32(bmp + 14) != 40 ||
	    get_unaligned_le16(bmp + 26) != 1 || get_unaligned_le16(bmp + 28) != 24 ||
	    get_unaligned_le32(bmp + 30))
		return -EINVAL;

	offset = get_unaligned_le32(bmp + 10);
	width = get_unaligned_le32(bmp + 18);
	height = get_unaligned_le32(bmp + 22);
	if (offset < HONOR_LOGO_BMP_HEADER_SIZE || offset > length ||
	    !width || width > S32_MAX || !height || height > S32_MAX)
		return -EINVAL;

	pixels_size = ALIGN((u64)width * 3, 4) * height;
	if (pixels_size > length - offset)
		return -EINVAL;

	image_size = get_unaligned_le32(bmp + 34);
	if (image_size && (image_size < pixels_size || image_size > length - offset))
		return -EINVAL;

	return 0;
}

static void honor_logo_free(struct kref *ref)
{
	struct honor_logo_device *logo = container_of(ref, struct honor_logo_device, ref);

	kfree(logo);
}

static int honor_logo_open(struct inode *inode, struct file *file)
{
	struct honor_logo_device *logo = container_of(file->private_data, struct honor_logo_device, misc);
	struct honor_logo_file *state;

	state = kzalloc(sizeof(*state), GFP_KERNEL);
	if (!state)
		return -ENOMEM;

	kref_get(&logo->ref);
	state->logo = logo;
	mutex_init(&state->lock);
	file->private_data = state;
	return stream_open(inode, file);
}

static int honor_logo_release(struct inode *inode, struct file *file)
{
	struct honor_logo_file *state = file->private_data;

	kvfree(state->bmp);
	kref_put(&state->logo->ref, honor_logo_free);
	kfree(state);
	return 0;
}

static ssize_t honor_logo_write(struct file *file, const char __user *input, size_t count, loff_t *pos)
{
	struct honor_logo_file *state = file->private_data;
	ssize_t ret = count;

	if (!count)
		return 0;

	mutex_lock(&state->lock);
	if (count > SZ_1M - state->length) {
		ret = -EFBIG;
		goto unlock;
	}
	if (!state->bmp) {
		state->bmp = kvmalloc(SZ_1M, GFP_KERNEL_ACCOUNT);
		if (!state->bmp) {
			ret = -ENOMEM;
			goto unlock;
		}
	}
	if (copy_from_user(state->bmp + state->length, input, count)) {
		ret = -EFAULT;
		goto unlock;
	}
	state->length += count;
unlock:
	mutex_unlock(&state->lock);
	return ret;
}

static long honor_logo_ioctl(struct file *file, unsigned int cmd, unsigned long arg)
{
	struct honor_logo_file *state = file->private_data;
	struct honor_logo_device *logo = state->logo;
	struct magicbookartd_boot_logo_info info = {};
	int ret;

	switch (cmd) {
	case MAGICBOOKARTD_BOOT_LOGO_GET_INFO:
		mutex_lock(&logo->lock);
		ret = logo->wdev ? honor_logo_query(logo->wdev, &info) : -ENODEV;
		mutex_unlock(&logo->lock);
		if (ret)
			return ret;
		return copy_to_user((void __user *)arg, &info, sizeof(info)) ? -EFAULT : 0;
	case MAGICBOOKARTD_BOOT_LOGO_VALIDATE:
		mutex_lock(&state->lock);
		ret = honor_logo_validate(state->bmp, state->length);
		mutex_unlock(&state->lock);
		return ret;
	case MAGICBOOKARTD_BOOT_LOGO_RESET:
		if (!(file->f_mode & FMODE_WRITE))
			return -EBADF;
		mutex_lock(&logo->lock);
		ret = logo->wdev ? honor_logo_reset(logo->wdev) : -ENODEV;
		mutex_unlock(&logo->lock);
		return ret;
	default:
		return -ENOTTY;
	}
}

static const struct file_operations honor_logo_fops = {
	.owner = THIS_MODULE,
	.open = honor_logo_open,
	.release = honor_logo_release,
	.write = honor_logo_write,
	.unlocked_ioctl = honor_logo_ioctl,
	.compat_ioctl = compat_ptr_ioctl,
};

static void honor_logo_unregister(void *data)
{
	struct honor_logo_device *logo = data;

	misc_deregister(&logo->misc);
	mutex_lock(&logo->lock);
	logo->wdev = NULL;
	mutex_unlock(&logo->lock);
	kref_put(&logo->ref, honor_logo_free);
}

int magicbookartd_boot_logo_register(struct wmi_device *wdev)
{
	struct honor_logo_device *logo;
	int ret;

	logo = kzalloc(sizeof(*logo), GFP_KERNEL);
	if (!logo)
		return -ENOMEM;

	kref_init(&logo->ref);
	mutex_init(&logo->lock);
	logo->wdev = wdev;
	logo->misc.minor = MISC_DYNAMIC_MINOR;
	logo->misc.name = "honor-boot-logo";
	logo->misc.fops = &honor_logo_fops;
	logo->misc.parent = &wdev->dev;
	logo->misc.mode = 0600;

	ret = misc_register(&logo->misc);
	if (ret) {
		kref_put(&logo->ref, honor_logo_free);
		return ret;
	}
	return devm_add_action_or_reset(&wdev->dev, honor_logo_unregister, logo);
}
