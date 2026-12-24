// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;
using System.Linq;

namespace UnityEngine.EventSystems
{
    public abstract class UIBehaviour : MonoBehaviour
    {
    }

    public abstract class BaseInputModule : UIBehaviour
    {
    }

    public class BaseEventData
    {
        public BaseEventData(EventSystem eventSystem)
        {
        }

        public BaseInputModule currentInputModule { get; internal set; }

        public bool used { get; private set; }

        public void Use() => used = true;
    }

    public sealed class PointerEventData : BaseEventData
    {
        public PointerEventData(EventSystem eventSystem)
            : base(eventSystem)
        {
        }

        public enum InputButton { Left, Right, Middle }

        public InputButton button { get; set; }

        public Vector2 position { get; set; }

        public Vector2 scrollDelta { get; set; }

        public bool useDragThreshold { get; set; } = true;

        public Camera enterEventCamera { get; internal set; }

        public Camera pressEventCamera { get; internal set; }
    }

    public sealed class EventSystem : UIBehaviour
    {
        public static EventSystem current { get; private set; }

        public GameObject currentSelectedGameObject { get; private set; }

        public void SetSelectedGameObject(GameObject selected) => SetSelectedGameObject(selected, new BaseEventData(this));

        public void SetSelectedGameObject(GameObject selected, BaseEventData pointer)
        {
            if (selected != currentSelectedGameObject)
            {
                ExecuteEvents.Execute(currentSelectedGameObject, pointer, ExecuteEvents.deselectHandler);
                currentSelectedGameObject = selected;
                ExecuteEvents.Execute(selected, pointer, ExecuteEvents.selectHandler);
            }
        }

        private void OnEnable() => current = this;

        private void Update()
        {
            ExecuteEvents.Execute(currentSelectedGameObject, new BaseEventData(this), ExecuteEvents.updateSelectedHandler);
            Event.Waiting.Clear();
        }
    }

    public interface IEventSystemHandler
    {
    }

    public interface IPointerEnterHandler : IEventSystemHandler
    {
        void OnPointerEnter(PointerEventData eventData);
    }

    public interface IPointerExitHandler : IEventSystemHandler
    {
        void OnPointerExit(PointerEventData eventData);
    }

    public interface IPointerMoveHandler : IEventSystemHandler
    {
        void OnPointerMove(PointerEventData eventData);
    }

    public interface IPointerDownHandler : IEventSystemHandler
    {
        void OnPointerDown(PointerEventData eventData);
    }

    public interface IPointerUpHandler : IEventSystemHandler
    {
        void OnPointerUp(PointerEventData eventData);
    }

    public interface IInitializePotentialDragHandler : IEventSystemHandler
    {
        void OnInitializePotentialDrag(PointerEventData eventData);
    }

    public interface IDragHandler : IEventSystemHandler
    {
        void OnDrag(PointerEventData eventData);
    }

    public interface IScrollHandler : IEventSystemHandler
    {
        void OnScroll(PointerEventData eventData);
    }

    public interface ISelectHandler : IEventSystemHandler
    {
        void OnSelect(BaseEventData eventData);
    }

    public interface IDeselectHandler : IEventSystemHandler
    {
        void OnDeselect(BaseEventData eventData);
    }

    public interface IUpdateSelectedHandler : IEventSystemHandler
    {
        void OnUpdateSelected(BaseEventData eventData);
    }

    public static class ExecuteEvents
    {
        public delegate void EventFunction<T1>(T1 handler, BaseEventData eventData);

        public static EventFunction<IPointerEnterHandler> pointerEnterHandler { get; } =
            (handler, e) => handler.OnPointerEnter((PointerEventData)e);

        public static EventFunction<IPointerExitHandler> pointerExitHandler { get; } =
            (handler, e) => handler.OnPointerExit((PointerEventData)e);

        public static EventFunction<IPointerMoveHandler> pointerMoveHandler { get; } =
            (handler, e) => handler.OnPointerMove((PointerEventData)e);

        public static EventFunction<IPointerDownHandler> pointerDownHandler { get; } =
            (handler, e) => handler.OnPointerDown((PointerEventData)e);

        public static EventFunction<IPointerUpHandler> pointerUpHandler { get; } =
            (handler, e) => handler.OnPointerUp((PointerEventData)e);

        public static EventFunction<IInitializePotentialDragHandler> initializePotentialDrag { get; } =
            (handler, e) => handler.OnInitializePotentialDrag((PointerEventData)e);

        public static EventFunction<IDragHandler> dragHandler { get; } =
            (handler, e) => handler.OnDrag((PointerEventData)e);

        public static EventFunction<IScrollHandler> scrollHandler { get; } =
            (handler, e) => handler.OnScroll((PointerEventData)e);

        public static EventFunction<ISelectHandler> selectHandler { get; } = (handler, e) => handler.OnSelect(e);

        public static EventFunction<IDeselectHandler> deselectHandler { get; } = (handler, e) => handler.OnDeselect(e);

        public static EventFunction<IUpdateSelectedHandler> updateSelectedHandler { get; } =
            (handler, e) => handler.OnUpdateSelected(e);

        public static bool Execute<T>(GameObject target, BaseEventData eventData, EventFunction<T> functor)
            where T : IEventSystemHandler
        {
            if (target == null)
            {
                return false;
            }
            T[] handlers = target.Components.OfType<Behaviour>().Where(one => one.On).OfType<T>().ToArray();
            foreach (T handler in handlers)
            {
                Debug.Try(() => functor(handler, eventData));
            }
            return handlers.Length > 0;
        }
    }
}
