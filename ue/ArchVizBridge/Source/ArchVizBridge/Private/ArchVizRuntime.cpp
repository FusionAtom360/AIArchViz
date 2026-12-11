// SPDX-License-Identifier: MIT

#include "ArchVizRuntime.h"

#include "ArchVizLoadCommon.h"
#include "ConstrainedDelaunay2.h"
#include "Polygon2.h"
#include "Components/PointLightComponent.h"
#include "Components/RectLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Engine/CollisionProfile.h"
#include "GameFramework/Actor.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/Crc.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz
{
	namespace
	{
		/** The element's own actor, or `Owner` when it has none. */
		AActor& Holder(AActor& Owner, const TMap<FString, AActor*>& Actors, const FString& Id)
		{
			AActor* Actor = Actors.FindRef(Id);
			return Actor ? *Actor : Owner;
		}
	}

	void AddCollision(AActor& Owner, const FScene& Scene, TMap<FString, UPrimitiveComponent*>& Out,
		const TMap<FString, AActor*>& Actors)
	{
		for (const FElement& Element : Scene.Elements)
		{
			// The faces of every prism as one triangle mesh. Convex solids are
			// not used: a world query does not find them on this component.
			TArray<FVector> Corners;
			TArray<int32> Faces;
			for (const FPrism& Prism : Element.Collision)
			{
				const auto Add = [&](const FVector2D& P, double Z) {
					return Corners.Add(FVector(P.X, P.Y, Z) - Element.Translation);
				};

				// The two ends. Not an ear clipper: the engine's cuts across a
				// notch whose corner lies on a diagonal.
				UE::Geometry::TConstrainedDelaunay2<double> Ends;
				Ends.Add(UE::Geometry::TPolygon2<double>(Prism.Outline));
				Ends.Triangulate();
				for (const double Z : { Prism.ZMin, Prism.ZMax })
				{
					const int32 First = Corners.Num();
					for (const FVector2D& P : Ends.Vertices)
					{
						Add(P, Z);
					}
					for (const UE::Geometry::FIndex3i& End : Ends.Triangles)
					{
						Faces.Append({ First + End.A, First + End.B, First + End.C });
					}
				}

				const int32 First = Corners.Num();
				const int32 Count = Prism.Outline.Num();
				for (const double Z : { Prism.ZMin, Prism.ZMax })
				{
					for (const FVector2D& P : Prism.Outline)
					{
						Add(P, Z);
					}
				}
				for (int32 I = 0; I < Count; ++I)
				{
					const int32 J = (I + 1) % Count;
					Faces.Append({ First + I, First + J, First + Count + J });
					Faces.Append({ First + I, First + Count + J, First + Count + I });
				}
			}
			if (Faces.IsEmpty())
			{
				continue;
			}
			AActor& Actor = Holder(Owner, Actors, Element.Id);
			UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(&Actor);
			Component->bUseComplexAsSimpleCollision = true;
			Component->SetCollisionProfileName(UCollisionProfile::BlockAll_ProfileName);
			Component->SetVisibility(false);
			Attach(Actor, *Component, Element.Translation);
			Component->CreateMeshSection_LinearColor(0, Corners, Faces, TArray<FVector>(), TArray<FVector2D>(),
				TArray<FLinearColor>(), TArray<FProcMeshTangent>(), true);
			Out.Add(Element.Id, Component);
		}
	}

	void StopFixtureShadows(const FScene& Scene, const TMap<FString, USceneComponent*>& Elements)
	{
		for (const FLight& Light : Scene.Lights)
		{
			if (UPrimitiveComponent* Fixture = Cast<UPrimitiveComponent>(Elements.FindRef(Light.Id)))
			{
				Fixture->SetCastShadow(false);
			}
		}
	}

	void AddLights(AActor& Owner, const FScene& Scene, TMap<FString, ULightComponent*>& Out,
		const TMap<FString, AActor*>& Actors)
	{
		for (const FLight& Light : Scene.Lights)
		{
			AActor& Actor = Holder(Owner, Actors, Light.Id);
			ULocalLightComponent* Component = nullptr;
			switch (Light.Kind)
			{
			case ELight::Point:
				Component = NewObject<UPointLightComponent>(&Actor);
				break;
			case ELight::Spot:
				Component = NewObject<USpotLightComponent>(&Actor);
				break;
			case ELight::Rect:
				Component = NewObject<URectLightComponent>(&Actor);
				break;
			}
			// A light component looks along +X.
			if (Light.Kind != ELight::Point)
			{
				Component->SetRelativeRotation(FRotator(-90, 0, 0));
			}
			Component->IntensityUnits = ELightUnits::Lumens;
			Component->Intensity = static_cast<float>(Light.Lumens);
			Component->bUseTemperature = true;
			Component->Temperature = static_cast<float>(Light.Kelvin);
			Attach(Actor, *Component, Light.Position);
			Out.Add(Light.Id, Component);
		}
	}

	FLinearColor StandInColor(const FString& MaterialId)
	{
		if (MaterialId.IsEmpty())
		{
			return FLinearColor(0.5f, 0.5f, 0.5f);
		}
		const uint32 Hash = FCrc::StrCrc32(*MaterialId);
		return FLinearColor::MakeFromHSV8(static_cast<uint8>(Hash), static_cast<uint8>(128 + (Hash >> 8) % 100), 220);
	}

	bool SetStandInMaterial(UPrimitiveComponent& Component, const FString& MaterialId)
	{
		UMaterialInterface* Base = LoadObject<UMaterialInterface>(
			nullptr, TEXT("/ArchVizBridge/M_ArchVizWorldAligned.M_ArchVizWorldAligned"));
		if (!Base)
		{
			return false;
		}
		UMaterialInstanceDynamic* Material = UMaterialInstanceDynamic::Create(Base, &Component);
		Material->SetScalarParameterValue(TEXT("TileSize"), TileSizeCm);
		Material->SetVectorParameterValue(TEXT("Color"), StandInColor(MaterialId));
		for (int32 I = 0; I < FMath::Max(1, Component.GetNumMaterials()); ++I)
		{
			Component.SetMaterial(I, Material);
		}
		return true;
	}
}
