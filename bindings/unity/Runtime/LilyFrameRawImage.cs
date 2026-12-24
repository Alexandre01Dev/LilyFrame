using UnityEngine;
using UnityEngine.UI;

namespace LilyFrame
{
    /// <summary>
    /// Shows a page in a Canvas, in the RawImage beside it. The page takes the size of the rectangle and the Canvas's
    /// own scale, and the pointer where it is not transparent: elsewhere it is for what is behind.
    /// </summary>
    [AddComponentMenu("LilyFrame/LilyFrame Raw Image")]
    [RequireComponent(typeof(RawImage))]
    public sealed class LilyFrameRawImage : LilyFrameInput, ICanvasRaycastFilter
    {
        private RawImage _image;
        private Material _material;

        protected override void OnEnable()
        {
            base.OnEnable();
            _image = GetComponent<RawImage>();
            _material = new Material(Resources.Load<Shader>("LilyFrame/Interface"))
            {
                hideFlags = HideFlags.HideAndDontSave,
            };
            _image.material = _material;
            // The texture's first row is the page's top, and Unity's is the bottom.
            _image.uvRect = new Rect(0, 1, 1, -1);
        }

        protected override void OnDisable()
        {
            base.OnDisable();
            _image.enabled = false;
            _image.texture = null;
            _image.material = null;
            Destroy(_material);
        }

        private void Update()
        {
            _image.texture = Shown.Texture;
            _image.enabled = Shown.Texture != null;
            Canvas canvas = _image.canvas;
            if (canvas == null)
            {
                return;
            }
            Rect rectangle = _image.rectTransform.rect;
            Shown.Width = Mathf.Max(1, Mathf.RoundToInt(rectangle.width));
            Shown.Height = Mathf.Max(1, Mathf.RoundToInt(rectangle.height));
            if (canvas.renderMode != RenderMode.WorldSpace)
            {
                Shown.Scale = Mathf.Clamp(canvas.scaleFactor, 0.25f, 8);
            }
        }

        /// <inheritdoc/>
        public override bool TryPlace(Vector2 screen, Camera camera, out Vector2 place)
        {
            RectTransform on = _image.rectTransform;
            bool there = RectTransformUtility.ScreenPointToLocalPointInRectangle(on, screen, camera, out Vector2 at);
            Rect rectangle = on.rect;
            place = new Vector2(
                (at.x - rectangle.xMin) * Shown.Width / rectangle.width,
                (rectangle.yMax - at.y) * Shown.Height / rectangle.height);
            return there && rectangle.width > 0 && rectangle.height > 0;
        }

        /// <inheritdoc/>
        protected override Vector2 CaretOnScreen(Vector2 caret, Vector2 pressed)
        {
            Canvas canvas = _image.canvas;
            if (canvas == null)
            {
                return pressed;
            }
            RectTransform on = _image.rectTransform;
            Rect rectangle = on.rect;
            var at = new Vector3(
                rectangle.xMin + caret.x * rectangle.width / Shown.Width,
                rectangle.yMax - caret.y * rectangle.height / Shown.Height);
            Camera camera = canvas.renderMode == RenderMode.ScreenSpaceOverlay ? null : canvas.worldCamera;
            return RectTransformUtility.WorldToScreenPoint(camera, on.TransformPoint(at));
        }

        bool ICanvasRaycastFilter.IsRaycastLocationValid(Vector2 screen, Camera camera) =>
            Pressed || (Shown != null && Shown.Page != null && TryPlace(screen, camera, out Vector2 place)
                && Shown.Page.AlphaAt(place.x, place.y) != 0);
    }
}
