using UnityEngine;

namespace LilyFrame
{
    /// <summary>
    /// Shows a page on a mesh of the scene, a quad for instance, by its texture coordinates: 0, 0 is the page's bottom
    /// left corner. The pointer needs a PhysicsRaycaster on the camera, beside the scene's EventSystem.
    /// </summary>
    [AddComponentMenu("LilyFrame/LilyFrame Mesh")]
    [RequireComponent(typeof(MeshRenderer), typeof(MeshCollider))]
    public sealed class LilyFrameMesh : LilyFrameInput
    {
        private MeshCollider _collider;
        private MeshRenderer _renderer;
        private Material _material;

        protected override void OnEnable()
        {
            base.OnEnable();
            _collider = GetComponent<MeshCollider>();
            _material = new Material(Resources.Load<Shader>("LilyFrame/Surface"))
            {
                hideFlags = HideFlags.HideAndDontSave,
                // The texture's first row is the page's top, and Unity's is the bottom.
                mainTextureScale = new Vector2(1, -1),
                mainTextureOffset = new Vector2(0, 1),
            };
            _renderer = GetComponent<MeshRenderer>();
            _renderer.sharedMaterial = _material;
        }

        protected override void OnDisable()
        {
            base.OnDisable();
            _renderer.enabled = false;
            Destroy(_material);
        }

        private void Update()
        {
            _material.mainTexture = Shown.Texture;
            _renderer.enabled = Shown.Texture != null;
        }

        /// <summary>The place on the page, in its CSS pixels, that a ray meets: for a pointer that is not the mouse,
        /// whose moves and presses the application gives to <see cref="LilyFramePage.Page"/>.</summary>
        public bool TryPlace(Ray ray, out Vector2 place)
        {
            bool there = _collider.Raycast(ray, out RaycastHit hit, Mathf.Infinity);
            place = there
                ? new Vector2(hit.textureCoord.x * Shown.Width, (1 - hit.textureCoord.y) * Shown.Height)
                : default;
            return there;
        }

        /// <inheritdoc/>
        public override bool TryPlace(Vector2 screen, Camera camera, out Vector2 place)
        {
            place = default;
            return camera != null && TryPlace(camera.ScreenPointToRay(screen), out place);
        }
    }
}
