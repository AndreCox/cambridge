// CamBridge addition: minimal image view control for the live camera
// preview. Not part of upstream libui — Linux/GTK3 backend only.
#include "uipriv_unix.h"

struct uiImageView {
	uiUnixControl c;
	GtkWidget *widget;
	cairo_surface_t *surface;
	int surfaceWidth;
	int surfaceHeight;
};

uiUnixControlAllDefaults(uiImageView)

static gboolean imageViewDraw(GtkWidget *widget, cairo_t *cr, gpointer data)
{
	uiImageView *v = (uiImageView *) data;
	GtkAllocation alloc;
	gint allocWidth, allocHeight;

	gtk_widget_get_allocation(widget, &alloc);
	allocWidth = alloc.width;
	allocHeight = alloc.height;

	// placeholder background until the first frame arrives
	cairo_set_source_rgb(cr, 0.12, 0.12, 0.12);
	cairo_paint(cr);

	if (v->surface == NULL || allocWidth <= 0 || allocHeight <= 0)
		return TRUE;

	// scale to fit the allocation, preserving aspect ratio, centered
	double sx = (double) allocWidth / (double) v->surfaceWidth;
	double sy = (double) allocHeight / (double) v->surfaceHeight;
	double scale = sx < sy ? sx : sy;
	double offsetX = ((double) allocWidth - (double) v->surfaceWidth * scale) / 2;
	double offsetY = ((double) allocHeight - (double) v->surfaceHeight * scale) / 2;

	cairo_save(cr);
	cairo_translate(cr, offsetX, offsetY);
	cairo_scale(cr, scale, scale);
	cairo_set_source_surface(cr, v->surface, 0, 0);
	cairo_paint(cr);
	cairo_restore(cr);

	return TRUE;
}

void uiImageViewSetPixels(uiImageView *v, void *pixels, int pixelWidth, int pixelHeight, int byteStride)
{
	cairo_surface_t *cs;
	uint8_t *data;
	uint8_t *pix = (uint8_t *) pixels;
	int y, x;

	if (pixelWidth <= 0 || pixelHeight <= 0 || pixelWidth > 8192 || pixelHeight > 8192)
		return;

	cs = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, pixelWidth, pixelHeight);
	if (cairo_surface_status(cs) != CAIRO_STATUS_SUCCESS) {
		cairo_surface_destroy(cs);
		return;
	}
	cairo_surface_flush(cs);

	data = (uint8_t *) cairo_image_surface_get_data(cs);
	int realStride = cairo_image_surface_get_stride(cs);

	// input is RGBA; cairo ARGB32 wants premultiplied 0xAARRGGBB
	for (y = 0; y < pixelHeight; y++) {
		uint32_t *row32 = (uint32_t *) (data + y * realStride);
		const uint8_t *inRow = pix + (size_t) y * byteStride;
		for (x = 0; x < pixelWidth; x++) {
			uint32_t a = inRow[x * 4 + 3];
			uint32_t r = inRow[x * 4 + 0];
			uint32_t g = inRow[x * 4 + 1];
			uint32_t b = inRow[x * 4 + 2];
			row32[x] = (a << 24) | (((r * a) / 255) << 16) | (((g * a) / 255) << 8) | ((b * a) / 255);
		}
	}
	cairo_surface_mark_dirty(cs);

	cairo_surface_t *old = v->surface;
	v->surface = cs;
	v->surfaceWidth = pixelWidth;
	v->surfaceHeight = pixelHeight;
	if (old != NULL)
		cairo_surface_destroy(old);

	gtk_widget_queue_draw(v->widget);
}

uiImageView *uiNewImageView(void)
{
	uiImageView *v;

	uiUnixNewControl(uiImageView, v);

	v->widget = gtk_drawing_area_new();
	v->surface = NULL;
	v->surfaceWidth = 0;
	v->surfaceHeight = 0;

	g_signal_connect(v->widget, "draw", G_CALLBACK(imageViewDraw), v);

	// reserve space before the first frame arrives
	gtk_widget_set_size_request(v->widget, 480, 270);

	return v;
}