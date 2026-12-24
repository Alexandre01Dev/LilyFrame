using LilyFrame.Embed;
using UnityEngine;
using UnityEngine.EventSystems;
#if ENABLE_INPUT_SYSTEM && LILYFRAME_INPUT_SYSTEM
using UnityEngine.InputSystem.UI;
#endif

namespace LilyFrame
{
    /// <summary>
    /// What the user does to a page shown somewhere, told by Unity's EventSystem: the scene needs one. A press gives
    /// the page the keyboard; it keeps it until something else is selected.
    /// </summary>
    [RequireComponent(typeof(LilyFramePage))]
    public abstract class LilyFrameInput : MonoBehaviour, IPointerEnterHandler, IPointerExitHandler,
        IPointerMoveHandler, IPointerDownHandler, IPointerUpHandler, IInitializePotentialDragHandler, IDragHandler,
        IScrollHandler, ISelectHandler, IDeselectHandler, IUpdateSelectedHandler
    {
        private readonly LilyFrameKeyboard _keyboard = new LilyFrameKeyboard();
        private bool _inside;
        private int _pressed;
        private bool _selected;
        private Vector2 _pressedAt;
        private Vector2 _place;
        private PageEvent _caret;

        /// <summary>The page shown.</summary>
        public LilyFramePage Shown { get; private set; }

        /// <summary>A button is held: the page has the pointer, also outside of it.</summary>
        protected bool Pressed => _pressed > 0;

        /// <summary>The place on the page, in its CSS pixels, of a point of the screen.</summary>
        /// <param name="screen">In pixels, from the screen's bottom left corner.</param>
        /// <param name="camera">The camera that sees it; null for a Canvas over the screen.</param>
        /// <param name="place">In CSS pixels, from the page's top left corner.</param>
        /// <returns>False when nothing of the page is in that direction.</returns>
        public abstract bool TryPlace(Vector2 screen, Camera camera, out Vector2 place);

        /// <summary>Where the page's caret is on the screen, in pixels from its bottom left corner.</summary>
        /// <param name="caret">Its bottom left corner, in CSS pixels.</param>
        /// <param name="pressed">Where the user last pressed, near enough when nothing better is known.</param>
        protected virtual Vector2 CaretOnScreen(Vector2 caret, Vector2 pressed) => pressed;

        protected virtual void OnEnable()
        {
            Shown = GetComponent<LilyFramePage>();
            Shown.Said += Hear;
            Shown.Page?.SetFocused(false);
        }

        protected virtual void OnDisable()
        {
            Deselect();
            _inside = false;
            _pressed = 0;
            Shown.Page?.PointerLeave();
            Shown.Said -= Hear;
        }

        private void OnApplicationFocus(bool focused)
        {
            if (_selected)
            {
                _keyboard.Leave(Shown.Page);
                Shown.Page?.SetFocused(focused);
            }
        }

        // ---- The pointer. ----

        void IPointerEnterHandler.OnPointerEnter(PointerEventData e) => _inside = true;

        void IPointerExitHandler.OnPointerExit(PointerEventData e)
        {
            _inside = false;
            LeaveUnlessHeld();
        }

        void IPointerMoveHandler.OnPointerMove(PointerEventData e) => Move(e);

        void IInitializePotentialDragHandler.OnInitializePotentialDrag(PointerEventData e) =>
            e.useDragThreshold = false;

        void IDragHandler.OnDrag(PointerEventData e)
        {
            // Inside, the same move is told already.
            if (!_inside)
            {
                Move(e);
            }
        }

        void IPointerDownHandler.OnPointerDown(PointerEventData e)
        {
            EventSystem.current.SetSelectedGameObject(gameObject, e);
            if (TryPlace(e, out Vector2 place))
            {
                _pressed++;
                _pressedAt = e.position;
                Shown.Page.PointerDown(place.x, place.y, Button(e), LilyFrameKeyboard.Held);
            }
        }

        void IPointerUpHandler.OnPointerUp(PointerEventData e)
        {
            if (Pressed)
            {
                TryPlace(e, out _);
                _pressed--;
                Shown.Page?.PointerUp(_place.x, _place.y, Button(e), LilyFrameKeyboard.Held);
                LeaveUnlessHeld();
            }
        }

        void IScrollHandler.OnScroll(PointerEventData e)
        {
            if (TryPlace(e, out Vector2 place))
            {
                // Unity counts up and left. A trackpad's turn comes in parts of a notch.
                Vector2 notches = -e.scrollDelta;
#if ENABLE_INPUT_SYSTEM && LILYFRAME_INPUT_SYSTEM
                if (e.currentInputModule is InputSystemUIInputModule)
                {
                    // That module counts six for a notch.
                    notches /= 6;
                }
#endif
                Shown.Page.Wheel(place.x, place.y, notches.x, notches.y, WheelUnit.Notches, LilyFrameKeyboard.Held);
            }
        }

        private void Move(PointerEventData e)
        {
            if (TryPlace(e, out Vector2 place))
            {
                Shown.Page.PointerMove(place.x, place.y, LilyFrameKeyboard.Held);
            }
        }

        private void LeaveUnlessHeld()
        {
            if (!_inside && !Pressed)
            {
                Shown.Page?.PointerLeave();
            }
        }

        private bool TryPlace(PointerEventData e, out Vector2 place)
        {
            place = default;
            if (Shown.Page == null
                || !TryPlace(e.position, Pressed ? e.pressEventCamera : e.enterEventCamera, out place))
            {
                return false;
            }
            _place = place;
            return true;
        }

        private static PointerButton Button(PointerEventData e) => e.button switch
        {
            PointerEventData.InputButton.Right => PointerButton.Right,
            PointerEventData.InputButton.Middle => PointerButton.Middle,
            _ => PointerButton.Left,
        };

        // ---- The keyboard. ----

        void ISelectHandler.OnSelect(BaseEventData e)
        {
            _selected = true;
            Shown.Page?.SetFocused(true);
        }

        void IDeselectHandler.OnDeselect(BaseEventData e) => Deselect();

        void IUpdateSelectedHandler.OnUpdateSelected(BaseEventData e)
        {
            if (Shown.Page != null)
            {
                // (Told at each frame: what shows the page may move.)
                Vector2 at = CaretOnScreen(new Vector2(_caret.X, _caret.Y + _caret.Height), _pressedAt);
                _keyboard.SetInputMethod(_caret.Value == 1, new Vector2(at.x, Screen.height - at.y));
                _keyboard.Read(Shown.Page);
                // The keys are the page's, not the interface's navigation.
                e.Use();
            }
        }

        private void Deselect()
        {
            if (_selected)
            {
                _selected = false;
                _keyboard.Leave(Shown.Page);
                _keyboard.SetInputMethod(false, default);
                Shown.Page?.SetFocused(false);
            }
        }

        private void Hear(PageEvent said)
        {
            if (said.Kind == EventKind.Caret)
            {
                _caret = said;
            }
        }
    }
}
