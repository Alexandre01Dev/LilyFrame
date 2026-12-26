// Stand-ins for Unity, written for this check: enough to run the package's components, no proof that Unity does the same.
// What is internal is the check's own, not Unity's.
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Threading;

namespace UnityEngine
{
    [Flags]
    public enum HideFlags { HideAndDontSave = 61 }

    public class Object
    {
        internal static readonly List<Object> Living = new List<Object>();
        private static readonly Queue<Object> DYING = new Queue<Object>();

        private bool _gone;

        public Object() => Living.Add(this);

        public string name { get; set; }

        public HideFlags hideFlags { get; set; }

        /// <summary>What is destroyed equals null.</summary>
        public static bool operator ==(Object a, Object b)
        {
            bool noA = a is null || a._gone;
            bool noB = b is null || b._gone;
            return noA || noB ? noA == noB : ReferenceEquals(a, b);
        }

        public static bool operator !=(Object a, Object b) => !(a == b);

        public override bool Equals(object other) => ReferenceEquals(this, other);

        public override int GetHashCode() => base.GetHashCode();

        /// <summary>At the end of the frame.</summary>
        public static void Destroy(Object obj)
        {
            if (!(obj is null))
            {
                DYING.Enqueue(obj);
            }
        }

        public static void DestroyImmediate(Object obj)
        {
            if (obj != null)
            {
                obj.End();
                obj._gone = true;
                Living.Remove(obj);
            }
        }

        internal static void Bury()
        {
            while (DYING.Count > 0)
            {
                DestroyImmediate(DYING.Dequeue());
            }
        }

        internal virtual void End()
        {
        }
    }

    public class Component : Object
    {
        public GameObject gameObject { get; internal set; }

        public Transform transform => gameObject.transform;

        public T GetComponent<T>() => gameObject.GetComponent<T>();

        public T GetComponentInChildren<T>() => gameObject.GetComponentInChildren<T>();
    }

    public class Behaviour : Component
    {
        private bool _enabled = true;
        private bool _woken;
        private bool _started;

        public bool enabled
        {
            get => _enabled;
            set
            {
                _enabled = value;
                Refresh();
            }
        }

        /// <summary>Enabled, in an object that is active.</summary>
        internal bool On { get; private set; }

        internal int Order => GetType().GetCustomAttribute<DefaultExecutionOrder>()?.order ?? 0;

        internal void Refresh()
        {
            bool on = _enabled && gameObject.activeInHierarchy;
            if (on != On)
            {
                On = on;
                _woken |= on;
                Tell(on ? "OnEnable" : "OnDisable");
            }
        }

        internal void Begin()
        {
            if (!_started)
            {
                _started = true;
                Tell("Start");
            }
        }

        /// <summary>Calls the method of that name, where the script has one.</summary>
        internal void Tell(string message)
        {
            const BindingFlags OWN = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic
                | BindingFlags.DeclaredOnly;
            for (Type type = GetType(); type != typeof(Behaviour); type = type.BaseType)
            {
                MethodInfo method = type.GetMethod(message, OWN);
                if (method != null)
                {
                    Debug.Try((Action)method.CreateDelegate(typeof(Action), this));
                    return;
                }
            }
        }

        internal override void End()
        {
            if (_woken)
            {
                Tell("OnDestroy");
            }
        }
    }

    public class MonoBehaviour : Behaviour
    {
        private string _repeated;
        private float _next;
        private float _rate;

        /// <summary>One method at a time.</summary>
        public void InvokeRepeating(string methodName, float time, float repeatRate)
        {
            _repeated = methodName;
            _next = Time.realtimeSinceStartup + time;
            _rate = repeatRate;
        }

        internal void Repeat()
        {
            if (_repeated != null && Time.realtimeSinceStartup >= _next)
            {
                _next += _rate;
                Tell(_repeated);
            }
        }
    }

    public class Transform : Component
    {
        internal readonly List<Transform> Children = new List<Transform>();

        public Transform parent { get; private set; }

        /// <summary>A place in the world is a pixel of the screen: each thing is in the middle of it, at the Canvas's scale.
        /// </summary>
        private float Scale => gameObject.InParents<Canvas>()?.scaleFactor ?? 1;

        public void SetParent(Transform parent, bool worldPositionStays)
        {
            this.parent = parent;
            parent.Children.Add(this);
        }

        public Vector3 TransformPoint(Vector3 position) =>
            new Vector3(Screen.width / 2f + position.x * Scale, Screen.height / 2f + position.y * Scale);

        public Vector3 TransformPoint(float x, float y, float z) => TransformPoint(new Vector3(x, y, z));

        internal Vector2 Local(Vector2 screen) =>
            new Vector2((screen.x - Screen.width / 2f) / Scale, (screen.y - Screen.height / 2f) / Scale);
    }

    public sealed class RectTransform : Transform
    {
        public Vector2 anchorMin { get; set; }

        public Vector2 anchorMax { get; set; }

        public Vector2 pivot { get; set; }

        public Vector2 anchoredPosition { get; set; }

        public Vector2 sizeDelta { get; set; }

        /// <summary>As with the pivot in the middle and no anchors.</summary>
        public Rect rect => new Rect(-sizeDelta.x / 2, -sizeDelta.y / 2, sizeDelta.x, sizeDelta.y);
    }

    public sealed class GameObject : Object
    {
        internal readonly List<Component> Components = new List<Component>();
        private bool _active = true;

        public GameObject(string name, params Type[] components)
        {
            this.name = name;
            Type place = components.Contains(typeof(RectTransform)) ? typeof(RectTransform) : typeof(Transform);
            transform = (Transform)AddComponent(place);
            foreach (Type component in components.Where(one => one != place))
            {
                AddComponent(component);
            }
        }

        public Transform transform { get; }

        public bool activeInHierarchy => _active && (transform?.parent?.gameObject.activeInHierarchy ?? true);

        public void SetActive(bool value)
        {
            _active = value;
            Refresh();
        }

        public T AddComponent<T>()
            where T : Component => (T)AddComponent(typeof(T));

        public Component AddComponent(Type componentType)
        {
            foreach (RequireComponent required in componentType.GetCustomAttributes<RequireComponent>(true))
            {
                foreach (Type type in required.Types.Where(type => !Components.Any(type.IsInstanceOfType)))
                {
                    AddComponent(type);
                }
            }
            var component = (Component)Activator.CreateInstance(componentType);
            component.gameObject = this;
            Components.Add(component);
            (component as Behaviour)?.Refresh();
            return component;
        }

        public T GetComponent<T>() => Components.OfType<T>().FirstOrDefault();

        public T GetComponentInChildren<T>() => Components.OfType<T>()
            .Concat(transform.Children.Select(child => child.GetComponentInChildren<T>()).Where(found => found != null))
            .FirstOrDefault();

        internal T InParents<T>()
            where T : class => GetComponent<T>() ?? transform.parent?.gameObject.InParents<T>();

        internal override void End()
        {
            SetActive(false);
            foreach (Transform child in transform.Children)
            {
                DestroyImmediate(child.gameObject);
            }
            foreach (Component component in Components)
            {
                DestroyImmediate(component);
            }
        }

        private void Refresh()
        {
            foreach (Behaviour behaviour in Components.OfType<Behaviour>().OrderBy(one => one.Order).ToArray())
            {
                behaviour.Refresh();
            }
            foreach (Transform child in transform.Children)
            {
                child.gameObject.Refresh();
            }
        }
    }

    /// <summary>What Unity does at each frame. What is posted to the main thread waits for the next one.</summary>
    internal sealed class Loop : SynchronizationContext
    {
        private readonly ConcurrentQueue<Action> _posted = new ConcurrentQueue<Action>();

        public override void Post(SendOrPostCallback d, object state) => _posted.Enqueue(() => d(state));

        public void Frame()
        {
            for (int left = _posted.Count; left > 0 && _posted.TryDequeue(out Action posted); left--)
            {
                Debug.Try(posted);
            }
            foreach (Behaviour behaviour in On())
            {
                behaviour.Begin();
            }
            foreach (string message in new[] { "Update", "LateUpdate" })
            {
                foreach (Behaviour behaviour in On().Where(one => one.On))
                {
                    behaviour.Tell(message);
                }
            }
            foreach (MonoBehaviour behaviour in On().OfType<MonoBehaviour>())
            {
                behaviour.Repeat();
            }
            Object.Bury();
            Thread.Sleep(4);
        }

        private static Behaviour[] On() =>
            Object.Living.OfType<Behaviour>().Where(one => one.On).OrderBy(one => one.Order).ToArray();
    }
}
