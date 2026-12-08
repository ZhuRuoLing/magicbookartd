#include <linux/device.h>
#include <linux/dmi.h>
#include <linux/leds.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/slab.h>
#include <linux/types.h>
#include <linux/unaligned.h>
#include <linux/wmi.h>

#include "magicbookartd_boot_logo.h"

#define HONOR_WMI_METHOD_GUID "ABBC0F5B-8EA1-11D1-A000-C90629100000"
#define HONOR_WMI_EVENT_GUID "ABBC0F5C-8EA1-11D1-A000-C90629100000"
#define HONOR_WMI_METHOD_ID 1
#define HONOR_WMI_KEYBOARD_GROUP 0x06
#define HONOR_WMI_GET_MODE 0x13
#define HONOR_WMI_SET_MODE 0x14

enum honor_firmware_mode {
	HONOR_MODE_OFF = 0x02,
	HONOR_MODE_LOW = 0x03,
	HONOR_MODE_HIGH = 0x04,
	HONOR_MODE_AUTO = 0x10,
};

enum honor_led_level {
	HONOR_LED_LOW = 1,
	HONOR_LED_HIGH = 2,
};

enum honor_backlight_event {
	HONOR_EVENT_OFF = 0x2b1,
	HONOR_EVENT_LOW = 0x2b2,
	HONOR_EVENT_HIGH = 0x2b3,
	HONOR_EVENT_AUTO = 0x2b4,
};

struct honor_wmi_reply {
	__le32 reserved;
	u8 status;
	u8 mode;
	u8 padding[254];
};

struct honor_backlight {
	struct led_classdev led;
	struct mutex lock;
	struct wmi_device *wdev;
};

static DEFINE_MUTEX(honor_event_lock);
static struct honor_backlight *honor_event_target;
static const bool honor_event_device = true;

static const struct dmi_system_id honor_backlight_dmi[] = {
	{
		.matches = {
			DMI_EXACT_MATCH(DMI_SYS_VENDOR, "HONOR"),
			DMI_EXACT_MATCH(DMI_PRODUCT_NAME, "MRA-XXX"),
			DMI_EXACT_MATCH(DMI_PRODUCT_VERSION, "M1020"),
		},
	},
	{}
};

static const struct wmi_device_id magicbookartd_wmi_ids[] = {
	{ HONOR_WMI_METHOD_GUID },
	{ HONOR_WMI_EVENT_GUID, &honor_event_device },
	{}
};
MODULE_DEVICE_TABLE(wmi, magicbookartd_wmi_ids);

static int honor_call(struct honor_backlight *backlight, u8 command, u8 mode)
{
	u8 request[64] = { HONOR_WMI_KEYBOARD_GROUP, command, mode };
	struct wmi_buffer input = {
		.length = sizeof(request),
		.data = request,
	};
	struct wmi_buffer output;
	const struct honor_wmi_reply *reply;
	int ret;

	ret = wmidev_invoke_method(backlight->wdev, 0, HONOR_WMI_METHOD_ID,
				   &input, &output, sizeof(*reply));
	if (ret < 0)
		return ret;

	reply = output.data;
	if (output.length != sizeof(*reply))
		ret = -EPROTO;
	else if (reply->status)
		ret = -EIO;
	else
		ret = reply->mode;
	kfree(output.data);

	return ret;
}

static int honor_mode_to_level(int mode)
{
	switch (mode) {
	case HONOR_MODE_OFF:
	case HONOR_MODE_AUTO:
		return LED_OFF;
	case HONOR_MODE_LOW:
		return HONOR_LED_LOW;
	case HONOR_MODE_HIGH:
		return HONOR_LED_HIGH;
	default:
		return -EPROTO;
	}
}

static enum led_brightness honor_brightness_get(struct led_classdev *led)
{
	struct honor_backlight *backlight = container_of(led, struct honor_backlight, led);
	int mode;

	mutex_lock(&backlight->lock);
	mode = honor_call(backlight, HONOR_WMI_GET_MODE, 0);
	mutex_unlock(&backlight->lock);

	return mode < 0 ? mode : honor_mode_to_level(mode);
}

static int honor_brightness_set(struct led_classdev *led, enum led_brightness level)
{
	struct honor_backlight *backlight = container_of(led, struct honor_backlight, led);
	u8 mode;
	int ret;

	switch ((unsigned int)level) {
	case LED_OFF:
		mode = HONOR_MODE_OFF;
		break;
	case HONOR_LED_LOW:
		mode = HONOR_MODE_LOW;
		break;
	case HONOR_LED_HIGH:
		mode = HONOR_MODE_HIGH;
		break;
	default:
		return -EINVAL;
	}

	mutex_lock(&backlight->lock);
	ret = honor_call(backlight, HONOR_WMI_SET_MODE, mode);
	if (ret >= 0) {
		ret = honor_call(backlight, HONOR_WMI_GET_MODE, 0);
		if (ret >= 0)
			ret = ret == mode ? 0 : -EIO;
	}
	mutex_unlock(&backlight->lock);

	return ret;
}

static void honor_backlight_notify(struct wmi_device *wdev, const struct wmi_buffer *event)
{
	struct honor_backlight *backlight;
	unsigned int level;

	if (event->length != sizeof(__le32))
		return;

	switch (get_unaligned_le32(event->data)) {
	case HONOR_EVENT_OFF:
	case HONOR_EVENT_AUTO:
		level = LED_OFF;
		break;
	case HONOR_EVENT_LOW:
		level = HONOR_LED_LOW;
		break;
	case HONOR_EVENT_HIGH:
		level = HONOR_LED_HIGH;
		break;
	default:
		return;
	}

	mutex_lock(&honor_event_lock);
	backlight = honor_event_target;
	if (backlight && backlight->wdev->dev.parent == wdev->dev.parent)
		led_classdev_notify_brightness_hw_changed(&backlight->led, level);
	mutex_unlock(&honor_event_lock);
}

static void honor_backlight_unpublish(void *data)
{
	mutex_lock(&honor_event_lock);
	if (honor_event_target == data)
		honor_event_target = NULL;
	mutex_unlock(&honor_event_lock);
}

static int honor_backlight_probe(struct wmi_device *wdev, const void *context)
{
	struct device *dev = &wdev->dev;
	struct honor_backlight *backlight;
	int level, ret;

	if (!dmi_check_system(honor_backlight_dmi))
		return -ENODEV;
	if (context == &honor_event_device)
		return IS_ENABLED(CONFIG_LEDS_BRIGHTNESS_HW_CHANGED) ? 0 : -ENODEV;

	backlight = devm_kzalloc(dev, sizeof(*backlight), GFP_KERNEL);
	if (!backlight)
		return -ENOMEM;

	backlight->wdev = wdev;
	mutex_init(&backlight->lock);
	backlight->led.name = "honor::kbd_backlight";
	backlight->led.max_brightness = HONOR_LED_HIGH;
	backlight->led.brightness_get = honor_brightness_get;
	backlight->led.brightness_set_blocking = honor_brightness_set;
	backlight->led.flags = LED_RETAIN_AT_SHUTDOWN;
	if (IS_ENABLED(CONFIG_LEDS_BRIGHTNESS_HW_CHANGED))
		backlight->led.flags |= LED_BRIGHT_HW_CHANGED;

	level = honor_brightness_get(&backlight->led);
	if (level < 0)
		return dev_err_probe(dev, level, "cannot read initial keyboard backlight mode\n");
	backlight->led.brightness = level;

	ret = devm_led_classdev_register(dev, &backlight->led);
	if (ret)
		return ret;

	if (IS_ENABLED(CONFIG_LEDS_BRIGHTNESS_HW_CHANGED)) {
		ret = devm_add_action_or_reset(dev, honor_backlight_unpublish, backlight);
		if (ret)
			return ret;

		mutex_lock(&honor_event_lock);
		if (honor_event_target)
			ret = -EBUSY;
		else
			honor_event_target = backlight;
		mutex_unlock(&honor_event_lock);
		if (ret)
			return ret;
	}

	ret = magicbookartd_boot_logo_register(wdev);
	if (ret)
		dev_warn(dev, "cannot register boot logo device: %d\n", ret);
	return 0;
}

static struct wmi_driver magicbookartd_wmi_driver = {
	.driver = {
		.name = "magicbookartd-wmi",
	},
	.id_table = magicbookartd_wmi_ids,
	.min_event_size = sizeof(__le32),
	.probe = honor_backlight_probe,
	.notify_new = honor_backlight_notify,
};
module_wmi_driver(magicbookartd_wmi_driver);

MODULE_DESCRIPTION("HONOR MagicBook Art WMI driver");
MODULE_LICENSE("GPL");
