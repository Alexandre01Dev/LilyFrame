// A stand-in for Unreal's header of this name: CoreMinimal.h says what it is worth.
#pragma once

#include <functional>

template <class FSignature>
using TFunction = std::function<FSignature>;
