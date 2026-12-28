# Compose an orbiting product preview

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Make the camera and lighting independent of the model transform. A group lets two related parts share a rotation while keeping local coordinates for placement.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.fletx) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.fletx
```

## Walkthrough

Render preview in a mounted Fletx page with a sized container. Enable orbit on the camera. Place the base and sphere under the same Group and provide a text fallback for hosts without a working renderer.

```froglet
include std.dom;
import lilyframe.willow.{Scene, Camera, Light, Group, Box, Sphere};

fun preview(): Node {
    const fallback = <p>Sphere on a square base</p>;
    return <Scene label="Product preview" fallback={fallback}>
        <Camera at={[0.0, 1.0, 4.0]} orbit={true}/>
        <Light strength={0.9}/>
        <Group turn={[0.0, 0.35, 0.0]}>
            <Box shape={[2.0, 0.2, 2.0]} at={[0.0, -0.6, 0.0]}/>
            <Sphere size={0.5} rings={24}/>
        </Group>
    </Scene>;
}
```

## Host integration

This example defines functions for the host to call. Type checking validates the source. To observe the behavior below, wire the function into the host described in the walkthrough.

## Expected behavior and recovery

The camera should move around both parts together. When WebGL is unavailable the fallback identifies the object. Supply three numbers for each position or rotation vector. Invalid transforms can raise a willow error.

## Extend the exercise

Change the rotation on the group to turn both parts. Then move the sphere within the group and compare the resulting motion. Use a lower ring count when measuring performance on small devices.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
