namespace LillyFrame.UI.Interop;

/// <summary>Return codes from experimental ABI 1. User-input failures are results, not exceptions.</summary>
public enum UiLayoutStatus : uint
{
    Ok = 0,
    InvalidArgument = 1,
    InvalidCount = 2,
    InvalidTree = 3,
    InvalidNode = 4,
    DepthLimit = 5,
    GeometryLimit = 6,
    BufferTooSmall = 7,
    Panic = 8,
    AllocationFailed = 9,
}
