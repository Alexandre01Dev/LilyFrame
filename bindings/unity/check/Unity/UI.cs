// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
namespace UnityEngine.Events
{
    public delegate void UnityAction();

    public delegate void UnityAction<T0>(T0 arg0);

    public class UnityEvent
    {
        private UnityAction _calls;

        public void AddListener(UnityAction call) => _calls += call;

        public void Invoke() => _calls?.Invoke();
    }

    public class UnityEvent<T0>
    {
        private UnityAction<T0> _calls;

        public void AddListener(UnityAction<T0> call) => _calls += call;

        public void Invoke(T0 arg0) => _calls?.Invoke(arg0);
    }
}

namespace UnityEngine.UI
{
    using Events;
    using EventSystems;

    public sealed class RawImage : UIBehaviour
    {
        public Texture texture { get; set; }

        public Material material { get; set; }

        public Rect uvRect { get; set; }

        public Canvas canvas => gameObject.InParents<Canvas>();

        public RectTransform rectTransform => (RectTransform)transform;
    }

    public sealed class Text : UIBehaviour
    {
        public string text { get; set; } = "";
    }

    public sealed class InputField : UIBehaviour
    {
        public string text { get; set; } = "";

        public SubmitEvent onSubmit { get; } = new SubmitEvent();

        public sealed class SubmitEvent : UnityEvent<string>
        {
        }
    }

    public sealed class Button : UIBehaviour
    {
        public ButtonClickedEvent onClick { get; } = new ButtonClickedEvent();

        public bool interactable { get; set; } = true;

        public sealed class ButtonClickedEvent : UnityEvent
        {
        }
    }

    public static class DefaultControls
    {
        public static GameObject CreateText(Resources resources) => Create<Text>();

        public static GameObject CreateInputField(Resources resources) => Create<InputField>();

        public static GameObject CreateButton(Resources resources)
        {
            GameObject button = Create<Button>();
            Create<Text>().transform.SetParent(button.transform, false);
            return button;
        }

        private static GameObject Create<T>() => new GameObject(typeof(T).Name, typeof(RectTransform), typeof(T));

        public struct Resources
        {
        }
    }
}
